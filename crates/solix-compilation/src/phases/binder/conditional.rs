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

/// Strips declarations and class members disabled by `@Conditional` before symbol registration
/// and type checking so disabled items emit zero errors, warnings, or bytecode.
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
                cls.members.retain(|member| {
                    let member_attrs = match member {
                        ClassMember::Field(field) => &field.attributes,
                        ClassMember::Method(method) => &method.attributes,
                        ClassMember::Constructor(ctor) => &ctor.attributes,
                        ClassMember::Destructor(dtor) => &dtor.attributes,
                        ClassMember::Operator(op) => &op.attributes,
                        ClassMember::Enum(nested_enum) => &nested_enum.attributes,
                        ClassMember::Class(nested_cls) => &nested_cls.attributes,
                        ClassMember::Interface(nested_iface) => &nested_iface.attributes,
                    };
                    should_keep_declaration(member_attrs, cfg_flags, source_id, errors)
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
                should_keep_declaration(&method.attributes, cfg_flags, source_id, errors)
            }
            Declaration::Field(field) => {
                should_keep_declaration(&field.attributes, cfg_flags, source_id, errors)
            }
            _ => true,
        });
    }
}
