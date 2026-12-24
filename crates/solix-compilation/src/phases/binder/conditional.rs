//! Pre-binding `@Conditional` compilation-flag stripping with AND semantics.

#![forbid(unsafe_code)]

use crate::BindingError;
use crate::phases::parser::statements::ProgramAst;
use crate::phases::parser::statements::declarations::{
    AttributeAnnotation, ClassMember, Declaration,
};
use crate::phases::parser::statements::expressions::{Expression, LiteralValue};
use std::collections::BTreeSet;

fn is_conditional_attr(attr: &AttributeAnnotation) -> bool {
    matches!(
        attr.path.as_slice(),
        [single] if single == "Conditional"
    ) || attr.path.as_slice() == ["solix", "core", "Conditional"]
}

fn evaluate_conditional_attr(
    attr: &AttributeAnnotation,
    cfg_flags: &BTreeSet<String>,
    source_id: u16,
    errors: &mut Vec<(u16, BindingError)>,
) -> bool {
    let mut flag_name: Option<String> = None;
    let mut enabled = true;
    let mut positional_index = 0usize;

    for arg in &attr.args {
        let target_name = if let Some(name) = &arg.name {
            name.as_str()
        } else {
            let slot = positional_index;
            positional_index += 1;
            match slot {
                0 => "flag",
                1 => "enabled",
                _ => {
                    errors.push((
                        source_id,
                        BindingError::UnknownAttributeArgument {
                            attr_name: "Conditional".to_string(),
                            arg_name: format!("arg[{slot}]"),
                            span: arg.span.to_source_span(),
                        },
                    ));
                    return false;
                }
            }
        };

        match target_name {
            "flag" => match &arg.value {
                Expression::Literal {
                    value: LiteralValue::String(text),
                    ..
                } => {
                    flag_name = Some(text.clone());
                }
                _ => {
                    errors.push((
                        source_id,
                        BindingError::NonConstantAttributeArg {
                            attr_name: "Conditional".to_string(),
                            span: arg.value.span().to_source_span(),
                        },
                    ));
                    return false;
                }
            },
            "enabled" => match &arg.value {
                Expression::Literal {
                    value: LiteralValue::Bool(flag_val),
                    ..
                } => {
                    enabled = *flag_val;
                }
                _ => {
                    errors.push((
                        source_id,
                        BindingError::NonConstantAttributeArg {
                            attr_name: "Conditional".to_string(),
                            span: arg.value.span().to_source_span(),
                        },
                    ));
                    return false;
                }
            },
            other => {
                errors.push((
                    source_id,
                    BindingError::UnknownAttributeArgument {
                        attr_name: "Conditional".to_string(),
                        arg_name: other.to_string(),
                        span: arg.span.to_source_span(),
                    },
                ));
                return false;
            }
        }
    }

    let Some(flag) = flag_name else {
        errors.push((
            source_id,
            BindingError::MissingAttributeArgument {
                attr_name: "Conditional".to_string(),
                field_name: "flag".to_string(),
                span: attr.span.to_source_span(),
            },
        ));
        return false;
    };

    cfg_flags.contains(&flag) == enabled
}

fn should_keep_declaration(
    attrs: &[AttributeAnnotation],
    cfg_flags: &BTreeSet<String>,
    source_id: u16,
    errors: &mut Vec<(u16, BindingError)>,
) -> bool {
    // AND semantics: every @Conditional on the declaration must match.
    let mut keep = true;
    for attr in attrs {
        if is_conditional_attr(attr)
            && !evaluate_conditional_attr(attr, cfg_flags, source_id, errors)
        {
            keep = false;
        }
    }
    keep
}

fn strip_conditional_in_block(
    block: &mut crate::phases::parser::statements::control_flow::BlockStatement,
    cfg_flags: &BTreeSet<String>,
    source_id: u16,
    errors: &mut Vec<(u16, BindingError)>,
) -> bool {
    if !should_keep_declaration(&block.attributes, cfg_flags, source_id, errors) {
        return false;
    }
    // Remove @Conditional annotations once satisfied so downstream passes only see active attrs.
    block.attributes.retain(|attr| !is_conditional_attr(attr));
    block.statements.retain_mut(|stmt| match stmt {
        crate::phases::parser::statements::Statement::Block(inner) => {
            strip_conditional_in_block(inner, cfg_flags, source_id, errors)
        }
        other => {
            strip_conditional_in_statement(other, cfg_flags, source_id, errors);
            true
        }
    });
    true
}

fn strip_conditional_in_statement(
    stmt: &mut crate::phases::parser::statements::Statement,
    cfg_flags: &BTreeSet<String>,
    source_id: u16,
    errors: &mut Vec<(u16, BindingError)>,
) {
    use crate::phases::parser::statements::Statement;
    match stmt {
        Statement::Block(block) => {
            if !strip_conditional_in_block(block, cfg_flags, source_id, errors) {
                block.attributes.clear();
                block.statements.clear();
            }
        }
        Statement::If(if_stmt) => {
            strip_conditional_in_statement(&mut if_stmt.then_branch, cfg_flags, source_id, errors);
            if let Some(else_branch) = &mut if_stmt.else_branch {
                strip_conditional_in_statement(else_branch, cfg_flags, source_id, errors);
            }
        }
        Statement::While(while_stmt) => {
            strip_conditional_in_statement(&mut while_stmt.body, cfg_flags, source_id, errors);
        }
        Statement::DoWhile(do_stmt) => {
            strip_conditional_in_statement(&mut do_stmt.body, cfg_flags, source_id, errors);
        }
        Statement::For(for_stmt) => {
            strip_conditional_in_statement(&mut for_stmt.body, cfg_flags, source_id, errors);
        }
        Statement::Switch(switch_stmt) => {
            for case_clause in &mut switch_stmt.cases {
                case_clause.statements.retain_mut(|inner| match inner {
                    Statement::Block(block) => {
                        strip_conditional_in_block(block, cfg_flags, source_id, errors)
                    }
                    other => {
                        strip_conditional_in_statement(other, cfg_flags, source_id, errors);
                        true
                    }
                });
            }
            if let Some(default_stmts) = &mut switch_stmt.default_case {
                default_stmts.retain_mut(|inner| match inner {
                    Statement::Block(block) => {
                        strip_conditional_in_block(block, cfg_flags, source_id, errors)
                    }
                    other => {
                        strip_conditional_in_statement(other, cfg_flags, source_id, errors);
                        true
                    }
                });
            }
        }
        Statement::Try(try_stmt) => {
            if !strip_conditional_in_block(&mut try_stmt.try_block, cfg_flags, source_id, errors) {
                try_stmt.try_block.attributes.clear();
                try_stmt.try_block.statements.clear();
            }
            for catch_clause in &mut try_stmt.catch_clauses {
                if !strip_conditional_in_block(
                    &mut catch_clause.block,
                    cfg_flags,
                    source_id,
                    errors,
                ) {
                    catch_clause.block.attributes.clear();
                    catch_clause.block.statements.clear();
                }
            }
            if let Some(finally_block) = &mut try_stmt.finally_block
                && !strip_conditional_in_block(finally_block, cfg_flags, source_id, errors)
            {
                finally_block.attributes.clear();
                finally_block.statements.clear();
            }
        }
        _ => {}
    }
}

/// Strips declarations, class members, and `@Conditional` blocks disabled by compilation flags
/// before symbol registration and type checking so disabled items emit zero errors, warnings, or bytecode.
pub fn strip_conditional_declarations(
    asts: &mut [Option<ProgramAst>],
    external_source_ids: &std::collections::HashSet<u16>,
    cfg_flags: &BTreeSet<String>,
    errors: &mut Vec<(u16, BindingError)>,
) {
    for (source_idx, ast_opt) in asts.iter_mut().enumerate() {
        let Ok(source_id) = u16::try_from(source_idx) else {
            break;
        };
        if external_source_ids.contains(&source_id) {
            continue;
        }
        let Some(program_ast) = ast_opt.as_mut() else {
            continue;
        };
        program_ast.declarations.retain_mut(|decl| match decl {
            Declaration::Class(cls) => {
                if !should_keep_declaration(&cls.attributes, cfg_flags, source_id, errors) {
                    return false;
                }
                cls.members.retain_mut(|member| {
                    let keep = match member {
                        ClassMember::Field(field) => {
                            should_keep_declaration(&field.attributes, cfg_flags, source_id, errors)
                        }
                        ClassMember::Method(method) => should_keep_declaration(
                            &method.attributes,
                            cfg_flags,
                            source_id,
                            errors,
                        ),
                        ClassMember::Constructor(ctor) => {
                            should_keep_declaration(&ctor.attributes, cfg_flags, source_id, errors)
                        }
                        ClassMember::Destructor(dtor) => {
                            should_keep_declaration(&dtor.attributes, cfg_flags, source_id, errors)
                        }
                        ClassMember::Operator(op) => {
                            should_keep_declaration(&op.attributes, cfg_flags, source_id, errors)
                        }
                        ClassMember::Enum(nested_enum) => should_keep_declaration(
                            &nested_enum.attributes,
                            cfg_flags,
                            source_id,
                            errors,
                        ),
                        ClassMember::Class(nested_cls) => should_keep_declaration(
                            &nested_cls.attributes,
                            cfg_flags,
                            source_id,
                            errors,
                        ),
                        ClassMember::Interface(nested_iface) => should_keep_declaration(
                            &nested_iface.attributes,
                            cfg_flags,
                            source_id,
                            errors,
                        ),
                    };
                    if !keep {
                        return false;
                    }
                    match member {
                        ClassMember::Method(method) => {
                            if let Some(body) = &mut method.body {
                                strip_conditional_in_block(body, cfg_flags, source_id, errors);
                            }
                        }
                        ClassMember::Constructor(ctor) => {
                            strip_conditional_in_block(
                                &mut ctor.body,
                                cfg_flags,
                                source_id,
                                errors,
                            );
                        }
                        ClassMember::Destructor(dtor) => {
                            strip_conditional_in_block(
                                &mut dtor.body,
                                cfg_flags,
                                source_id,
                                errors,
                            );
                        }
                        ClassMember::Operator(op) => {
                            strip_conditional_in_block(&mut op.body, cfg_flags, source_id, errors);
                        }
                        _ => {}
                    }
                    true
                });
                true
            }
            Declaration::Interface(iface) => {
                if !should_keep_declaration(&iface.attributes, cfg_flags, source_id, errors) {
                    return false;
                }
                iface.methods.retain(|method| {
                    should_keep_declaration(&method.attributes, cfg_flags, source_id, errors)
                });
                true
            }
            Declaration::Enum(enum_decl) => {
                should_keep_declaration(&enum_decl.attributes, cfg_flags, source_id, errors)
            }
            Declaration::Method(method) => {
                if !should_keep_declaration(&method.attributes, cfg_flags, source_id, errors) {
                    return false;
                }
                if let Some(body) = &mut method.body {
                    strip_conditional_in_block(body, cfg_flags, source_id, errors);
                }
                true
            }
            Declaration::Field(field) => {
                should_keep_declaration(&field.attributes, cfg_flags, source_id, errors)
            }
            _ => true,
        });
    }
}
