//! Static API documentation generator for Solix projects and libraries.

#![forbid(unsafe_code)]

use crate::cli::DocArgs;
use anyhow::{Context, Result, bail};
use solix_common::project::ProjectManifest;
use solix_common::span::Span;
use solix_compilation::CompilationContext::CompilationContext;
use solix_compilation::CompilationOptions;
use solix_compilation::phases::lexing::lexer::lex_context;
use solix_compilation::phases::parser::parser::parse_context_resilient;
use solix_compilation::phases::parser::statements::{
    ClassDeclaration, ClassMember, Declaration, EnumDeclaration, GenericParameter,
    InterfaceDeclaration, MethodDeclaration, Modifier, Parameter,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Extracted documentation tag from a doc comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocTag {
    /// `@param <name> <description>`
    Param { name: String, description: String },
    /// `@return <description>`
    Return { description: String },
    /// `@throws <type> <description>`
    Throws {
        exception_type: String,
        description: String,
    },
    /// `@deprecated <reason>`
    Deprecated { reason: String },
}

/// Parsed doc comment containing narrative summary and structured tags.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedDocComment {
    /// Initial summary line.
    pub summary: String,
    /// Detailed markdown description body.
    pub description: String,
    /// Parsed tags (`@param`, `@return`, `@throws`, `@deprecated`).
    pub tags: Vec<DocTag>,
}

/// Documented class or interface member.
#[derive(Debug, Clone)]
pub struct DocumentedMember {
    pub name: String,
    pub kind: String,
    pub signature: String,
    pub modifiers: Vec<String>,
    pub doc: ParsedDocComment,
}

/// Documented type (class, interface, enum) or top-level function.
#[derive(Debug, Clone)]
pub struct DocumentedType {
    pub package_name: String,
    pub name: String,
    pub kind: String,
    pub modifiers: Vec<String>,
    pub extends_name: Option<String>,
    pub implements_names: Vec<String>,
    pub doc: ParsedDocComment,
    pub members: Vec<DocumentedMember>,
    pub enum_variants: Vec<(String, Option<String>)>,
}

/// Executes the `solix doc` command.
///
/// # Errors
/// Returns an error if source parsing or file writing fails.
pub fn execute_doc(args: DocArgs) -> Result<()> {
    let resolved_input = args
        .path
        .canonicalize()
        .unwrap_or_else(|_| args.path.clone());
    let (workspace_path, manifest_path_opt, single_source_file) = if resolved_input.is_file() {
        let parent_dir = resolved_input
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        if resolved_input.extension().is_some_and(|ext| ext == "slx") {
            (parent_dir, None, Some(resolved_input))
        } else {
            (parent_dir, Some(resolved_input), None)
        }
    } else {
        let manifest_opt = solix_common::project::find_manifest_path(&resolved_input);
        (resolved_input, manifest_opt, None)
    };

    let mut source_paths = Vec::new();
    let mut visited_dirs = HashSet::new();
    let mut project_name = "Untitled Project".to_string();
    let mut project_version = "1.0.0".to_string();
    let mut project_description = "Solix Application".to_string();

    if let Some(single_file) = single_source_file {
        push_unique_source_path(&mut source_paths, single_file);
    } else if let Some(ref manifest_path) = manifest_path_opt {
        let project_manifest = ProjectManifest::from_file(manifest_path).with_context(|| {
            format!(
                "[E0353] Failed to parse project manifest at '{}'",
                manifest_path.display()
            )
        })?;

        project_name = project_manifest.configuration.name.clone();
        project_version = project_manifest.configuration.version.clone();
        project_description = project_manifest
            .configuration
            .description
            .clone()
            .unwrap_or_else(|| "Solix Application".to_string());

        let effective_profile = args.profile.as_deref().unwrap_or("release");
        let resolved_profile = project_manifest
            .resolve_profile(effective_profile)
            .ok()
            .or_else(|| project_manifest.resolve_profile("default").ok());

        let source_entries = resolved_profile
            .map(|profile| profile.sources)
            .unwrap_or_else(|| vec!["src".to_string()]);

        for source_entry in &source_entries {
            let entry_path = workspace_path.join(source_entry);
            if entry_path.is_dir() {
                collect_solix_sources(&entry_path, &mut source_paths, &mut visited_dirs)?;
            } else if entry_path.is_file() && entry_path.extension().is_some_and(|ext| ext == "slx")
            {
                push_unique_source_path(&mut source_paths, entry_path);
            }
        }
    } else {
        let src_dir = workspace_path.join("src");
        if src_dir.is_dir() {
            collect_solix_sources(&src_dir, &mut source_paths, &mut visited_dirs)?;
        } else {
            collect_solix_sources(&workspace_path, &mut source_paths, &mut visited_dirs)?;
        }
    }

    if source_paths.is_empty() {
        bail!(
            "[E0353] No Solix source files (*.slx) found for documentation in '{}'",
            workspace_path.display()
        );
    }

    let mut compilation_options = CompilationOptions::new();
    let mut file_sources = Vec::new();

    for source_path in &source_paths {
        let source_content = fs::read_to_string(source_path).with_context(|| {
            format!(
                "[E0353] Failed to read source file '{}'",
                source_path.display()
            )
        })?;
        let relative_display = source_path
            .strip_prefix(&workspace_path)
            .unwrap_or(source_path)
            .display()
            .to_string();

        compilation_options =
            compilation_options.with_source(relative_display.clone(), source_content.clone());
        file_sources.push((relative_display, source_content));
    }

    let mut compilation_context = CompilationContext::new(compilation_options);
    let _ = lex_context(&mut compilation_context);
    let _parsing_diagnostics = parse_context_resilient(&mut compilation_context);

    let mut documented_types = Vec::new();

    for (source_index, program_ast_opt) in compilation_context.ast.iter().enumerate() {
        if let Some(program_ast) = program_ast_opt {
            let source_content = compilation_context
                .sources
                .get(source_index)
                .map(|content| content.as_str())
                .unwrap_or("");

            let package_name = program_ast
                .package
                .as_ref()
                .map(|package_statement| {
                    package_statement
                        .path
                        .iter()
                        .map(|segment_span| get_span_string(source_content, *segment_span))
                        .collect::<Vec<String>>()
                        .join(".")
                })
                .unwrap_or_else(|| "global".to_string());

            for declaration in &program_ast.declarations {
                if let Some(doc_type) =
                    extract_declaration_doc(declaration, &package_name, source_content)
                {
                    documented_types.push(doc_type);
                }
            }
        }
    }

    fs::create_dir_all(&args.output).with_context(|| {
        format!(
            "[E0352] Failed to create documentation output directory '{}'",
            args.output.display()
        )
    })?;

    let is_markdown =
        args.format.eq_ignore_ascii_case("markdown") || args.format.eq_ignore_ascii_case("md");

    if is_markdown {
        generate_markdown_docs(
            &args.output,
            &project_name,
            &project_version,
            &project_description,
            &documented_types,
        )?;
    } else {
        generate_html_docs(
            &args.output,
            &project_name,
            &project_version,
            &project_description,
            &documented_types,
        )?;
    }

    println!(
        "Generated API documentation for {} types into '{}'",
        documented_types.len(),
        args.output.display()
    );

    if args.open && !is_markdown {
        let index_file = args.output.join("index.html");
        open_in_browser(&index_file);
    }

    Ok(())
}

fn push_unique_source_path(discovered_paths: &mut Vec<PathBuf>, candidate: PathBuf) {
    let canonical_candidate = fs::canonicalize(&candidate).unwrap_or(candidate);
    if !discovered_paths.contains(&canonical_candidate) {
        discovered_paths.push(canonical_candidate);
    }
}

fn collect_solix_sources(
    current_dir: &Path,
    discovered_paths: &mut Vec<PathBuf>,
    visited_dirs: &mut HashSet<PathBuf>,
) -> Result<()> {
    if !current_dir.exists() {
        return Ok(());
    }
    let canonical_dir = fs::canonicalize(current_dir).unwrap_or_else(|_| current_dir.to_path_buf());
    if !visited_dirs.insert(canonical_dir) {
        return Ok(());
    }
    let read_dir = fs::read_dir(current_dir).with_context(|| {
        format!(
            "[E0353] Failed to read directory '{}'",
            current_dir.display()
        )
    })?;

    for entry_result in read_dir {
        let entry = entry_result?;
        let entry_path = entry.path();
        if entry_path.is_dir() {
            let directory_name = entry.file_name().to_string_lossy().to_string();
            if !directory_name.starts_with('.')
                && directory_name != "target"
                && directory_name != "build"
            {
                collect_solix_sources(&entry_path, discovered_paths, visited_dirs)?;
            }
        } else if entry_path.extension().is_some_and(|ext| ext == "slx") {
            push_unique_source_path(discovered_paths, entry_path);
        }
    }
    Ok(())
}

fn extract_declaration_doc(
    declaration: &Declaration,
    package_name: &str,
    source_content: &str,
) -> Option<DocumentedType> {
    match declaration {
        Declaration::Class(class_decl) => {
            Some(extract_class_doc(class_decl, package_name, source_content))
        }
        Declaration::Interface(iface_decl) => Some(extract_interface_doc(
            iface_decl,
            package_name,
            source_content,
        )),
        Declaration::Enum(enum_decl) => {
            Some(extract_enum_doc(enum_decl, package_name, source_content))
        }
        Declaration::Method(method_decl) => Some(extract_top_level_method_doc(
            method_decl,
            package_name,
            source_content,
        )),
        _ => None,
    }
}

fn extract_class_doc(
    class_decl: &ClassDeclaration,
    package_name: &str,
    source_content: &str,
) -> DocumentedType {
    let raw_doc = extract_preceding_doc_comment(source_content, class_decl.span);
    let parsed_doc = parse_doc_comment_text(&raw_doc);

    let raw_class_name = get_span_string(source_content, class_decl.name_span);
    let generic_suffix = format_generic_params(source_content, &class_decl.generic_params);
    let class_name = format!("{raw_class_name}{generic_suffix}");
    let modifiers_list = collect_modifiers(&class_decl.modifiers);

    let extends_name = class_decl
        .super_class
        .as_ref()
        .map(|base_type| get_span_string(source_content, base_type.span()));

    let implements_names: Vec<String> = class_decl
        .interfaces
        .iter()
        .map(|interface_type| get_span_string(source_content, interface_type.span()))
        .collect();

    let mut members_list = Vec::new();

    for member_item in &class_decl.members {
        match member_item {
            ClassMember::Method(method_decl) => {
                let member_doc = extract_preceding_doc_comment(source_content, method_decl.span);
                let method_name = get_span_string(source_content, method_decl.name_span);
                let method_generics =
                    format_generic_params(source_content, &method_decl.generic_params);
                let parameters_signature =
                    format_parameters(source_content, &method_decl.parameters);
                let method_modifiers = collect_modifiers(&method_decl.modifiers);

                let return_type_str =
                    get_span_string(source_content, method_decl.return_type.span());
                let signature_display = format!(
                    "{return_type_str} {method_name}{method_generics}({parameters_signature})"
                );

                members_list.push(DocumentedMember {
                    name: method_name,
                    kind: "method".to_string(),
                    signature: signature_display,
                    modifiers: method_modifiers,
                    doc: parse_doc_comment_text(&member_doc),
                });
            }
            ClassMember::Constructor(ctor_decl) => {
                let member_doc = extract_preceding_doc_comment(source_content, ctor_decl.span);
                let ctor_name = "constructor".to_string();
                let parameters_signature = format_parameters(source_content, &ctor_decl.parameters);
                let ctor_modifiers = collect_modifiers(&ctor_decl.modifiers);

                let signature_display = format!("{raw_class_name}({parameters_signature})");

                members_list.push(DocumentedMember {
                    name: ctor_name,
                    kind: "constructor".to_string(),
                    signature: signature_display,
                    modifiers: ctor_modifiers,
                    doc: parse_doc_comment_text(&member_doc),
                });
            }
            ClassMember::Destructor(destructor_decl) => {
                let member_doc =
                    extract_preceding_doc_comment(source_content, destructor_decl.span);
                let dtor_name = get_span_string(source_content, destructor_decl.name_span);
                let display_name = format!("~{dtor_name}");
                let signature_display = format!("~{dtor_name}()");

                members_list.push(DocumentedMember {
                    name: display_name,
                    kind: "destructor".to_string(),
                    signature: signature_display,
                    modifiers: Vec::new(),
                    doc: parse_doc_comment_text(&member_doc),
                });
            }
            ClassMember::Field(field_decl) => {
                let member_doc = extract_preceding_doc_comment(source_content, field_decl.span);
                let field_name = get_span_string(source_content, field_decl.name_span);
                let field_modifiers = collect_modifiers(&field_decl.modifiers);

                let field_type_str = get_span_string(source_content, field_decl.field_type.span());
                let signature_display = format!("{field_type_str} {field_name}");

                members_list.push(DocumentedMember {
                    name: field_name,
                    kind: "field".to_string(),
                    signature: signature_display,
                    modifiers: field_modifiers,
                    doc: parse_doc_comment_text(&member_doc),
                });
            }
            ClassMember::Operator(operator_decl) => {
                let member_doc = extract_preceding_doc_comment(source_content, operator_decl.span);
                let operator_token_str = operator_decl.operator_token.as_static_str();
                let operator_name = format!("operator{operator_token_str}");
                let operator_modifiers = collect_modifiers(&operator_decl.modifiers);
                let parameters_signature =
                    format_parameters(source_content, &operator_decl.parameters);

                let return_type_str =
                    get_span_string(source_content, operator_decl.return_type.span());
                let signature_display = format!(
                    "{return_type_str} operator{operator_token_str}({parameters_signature})"
                );

                members_list.push(DocumentedMember {
                    name: operator_name,
                    kind: "operator".to_string(),
                    signature: signature_display,
                    modifiers: operator_modifiers,
                    doc: parse_doc_comment_text(&member_doc),
                });
            }
            _ => {}
        }
    }

    DocumentedType {
        package_name: package_name.to_string(),
        name: class_name,
        kind: "class".to_string(),
        modifiers: modifiers_list,
        extends_name,
        implements_names,
        doc: parsed_doc,
        members: members_list,
        enum_variants: Vec::new(),
    }
}

fn extract_interface_doc(
    iface_decl: &InterfaceDeclaration,
    package_name: &str,
    source_content: &str,
) -> DocumentedType {
    let raw_doc = extract_preceding_doc_comment(source_content, iface_decl.span);
    let parsed_doc = parse_doc_comment_text(&raw_doc);

    let raw_iface_name = get_span_string(source_content, iface_decl.name_span);
    let generic_suffix = format_generic_params(source_content, &iface_decl.generic_params);
    let iface_name = format!("{raw_iface_name}{generic_suffix}");
    let modifiers_list = collect_modifiers(&iface_decl.modifiers);

    let super_interface_names: Vec<String> = iface_decl
        .super_interfaces
        .iter()
        .map(|iface_type| get_span_string(source_content, iface_type.span()))
        .collect();
    let extends_name = if super_interface_names.is_empty() {
        None
    } else {
        Some(super_interface_names.join(", "))
    };

    let mut members_list = Vec::new();

    for method_decl in &iface_decl.methods {
        let member_doc = extract_preceding_doc_comment(source_content, method_decl.span);
        let method_name = get_span_string(source_content, method_decl.name_span);
        let method_generics = format_generic_params(source_content, &method_decl.generic_params);
        let parameters_signature = format_parameters(source_content, &method_decl.parameters);
        let return_type_str = get_span_string(source_content, method_decl.return_type.span());
        let signature_display =
            format!("{return_type_str} {method_name}{method_generics}({parameters_signature})");
        let mut method_modifiers = collect_modifiers(&method_decl.modifiers);
        if method_modifiers.is_empty() {
            method_modifiers.push("public".to_string());
        }

        members_list.push(DocumentedMember {
            name: method_name,
            kind: "method".to_string(),
            signature: signature_display,
            modifiers: method_modifiers,
            doc: parse_doc_comment_text(&member_doc),
        });
    }

    DocumentedType {
        package_name: package_name.to_string(),
        name: iface_name,
        kind: "interface".to_string(),
        modifiers: modifiers_list,
        extends_name,
        implements_names: Vec::new(),
        doc: parsed_doc,
        members: members_list,
        enum_variants: Vec::new(),
    }
}

fn extract_enum_doc(
    enum_decl: &EnumDeclaration,
    package_name: &str,
    source_content: &str,
) -> DocumentedType {
    let raw_doc = extract_preceding_doc_comment(source_content, enum_decl.span);
    let parsed_doc = parse_doc_comment_text(&raw_doc);

    let enum_name = get_span_string(source_content, enum_decl.name_span);
    let modifiers_list: Vec<String> = enum_decl
        .modifiers
        .iter()
        .map(|modifier_item| modifier_item.as_str().to_string())
        .collect();

    let mut variants_list = Vec::new();

    for variant_item in &enum_decl.variants {
        let variant_doc = extract_preceding_doc_comment(source_content, variant_item.span);
        let variant_name = get_span_string(source_content, variant_item.name_span);
        let doc_opt = if variant_doc.trim().is_empty() {
            None
        } else {
            Some(variant_doc.trim().to_string())
        };
        variants_list.push((variant_name, doc_opt));
    }

    DocumentedType {
        package_name: package_name.to_string(),
        name: enum_name,
        kind: "enum".to_string(),
        modifiers: modifiers_list,
        extends_name: None,
        implements_names: Vec::new(),
        doc: parsed_doc,
        members: Vec::new(),
        enum_variants: variants_list,
    }
}

fn extract_top_level_method_doc(
    method_decl: &MethodDeclaration,
    package_name: &str,
    source_content: &str,
) -> DocumentedType {
    let raw_doc = extract_preceding_doc_comment(source_content, method_decl.span);
    let parsed_doc = parse_doc_comment_text(&raw_doc);

    let method_name = get_span_string(source_content, method_decl.name_span);
    let method_generics = format_generic_params(source_content, &method_decl.generic_params);
    let parameters_signature = format_parameters(source_content, &method_decl.parameters);
    let modifiers_list = collect_modifiers(&method_decl.modifiers);

    let return_type_str = get_span_string(source_content, method_decl.return_type.span());
    let signature_display =
        format!("{return_type_str} {method_name}{method_generics}({parameters_signature})");

    let member_entry = DocumentedMember {
        name: method_name.clone(),
        kind: "function".to_string(),
        signature: signature_display,
        modifiers: modifiers_list.clone(),
        doc: parsed_doc.clone(),
    };

    DocumentedType {
        package_name: package_name.to_string(),
        name: method_name,
        kind: "function".to_string(),
        modifiers: modifiers_list,
        extends_name: None,
        implements_names: Vec::new(),
        doc: parsed_doc,
        members: vec![member_entry],
        enum_variants: Vec::new(),
    }
}

fn collect_modifiers(modifiers: &[Modifier]) -> Vec<String> {
    modifiers
        .iter()
        .map(|modifier_item| modifier_item.as_str().to_string())
        .collect()
}

fn format_generic_params(source_content: &str, generic_params: &[GenericParameter]) -> String {
    if generic_params.is_empty() {
        return String::new();
    }
    let formatted = generic_params
        .iter()
        .map(|param_item| get_span_string(source_content, param_item.span))
        .collect::<Vec<String>>()
        .join(", ");
    format!("<{formatted}>")
}

fn format_parameters(source_content: &str, parameters: &[Parameter]) -> String {
    parameters
        .iter()
        .map(|param_item| {
            let param_type_str = get_span_string(source_content, param_item.param_type.span());
            let param_name = get_span_string(source_content, param_item.name_span);
            format!("{param_type_str} {param_name}")
        })
        .collect::<Vec<String>>()
        .join(", ")
}

fn get_span_string(source: &str, span: Span) -> String {
    source
        .get(span.start as usize..span.end as usize)
        .unwrap_or("")
        .to_string()
}

fn extract_preceding_doc_comment(source_text: &str, span: Span) -> String {
    let start_offset = span.start as usize;
    let Some(prefix) = source_text.get(..start_offset) else {
        return String::new();
    };
    let lines: Vec<&str> = prefix.lines().collect();
    if lines.is_empty() {
        return String::new();
    }

    let mut doc_lines = Vec::new();
    let mut index = lines.len() - 1;

    // Skip the declaration line itself if it does not contain a doc comment
    if index > 0 && !lines[index].trim().starts_with("///") && !lines[index].trim().ends_with("*/")
    {
        index -= 1;
    }

    while index > 0 && lines[index].trim().is_empty() {
        index -= 1;
    }

    while index < lines.len() {
        let line_trimmed = lines[index].trim();
        if let Some(stripped) = line_trimmed.strip_prefix("///") {
            doc_lines.push(stripped.trim().to_string());
            if index == 0 {
                break;
            }
            index -= 1;
        } else if line_trimmed.ends_with("*/") {
            let mut block_lines = Vec::new();
            let mut block_index = index;
            let mut found_start = false;
            loop {
                let raw_line = lines[block_index].trim();
                let cleaned = raw_line
                    .trim_start_matches("/*")
                    .trim_end_matches("*/")
                    .trim_start_matches('*')
                    .trim();
                if !cleaned.is_empty() {
                    block_lines.push(cleaned.to_string());
                }
                if raw_line.starts_with("/*") {
                    found_start = true;
                    break;
                }
                if block_index == 0 {
                    break;
                }
                block_index -= 1;
            }
            if found_start {
                doc_lines.extend(block_lines);
            }
            break;
        } else {
            break;
        }
    }

    if doc_lines.is_empty() {
        String::new()
    } else {
        doc_lines.reverse();
        doc_lines.join("\n")
    }
}

/// Parses raw doc comment text into a structured `ParsedDocComment`.
#[must_use]
pub fn parse_doc_comment_text(raw_doc: &str) -> ParsedDocComment {
    let trimmed = raw_doc.trim();
    if trimmed.is_empty() {
        return ParsedDocComment::default();
    }

    let mut description_lines = Vec::new();
    let mut parsed_tags = Vec::new();

    for line in trimmed.lines() {
        let line_trimmed = line.trim();
        if let Some(rest) = line_trimmed.strip_prefix("@param") {
            let mut parts = rest.trim().splitn(2, ' ');
            let param_name = parts.next().unwrap_or("").trim().to_string();
            let param_desc = parts.next().unwrap_or("").trim().to_string();
            parsed_tags.push(DocTag::Param {
                name: param_name,
                description: param_desc,
            });
        } else if let Some(rest) = line_trimmed.strip_prefix("@return") {
            parsed_tags.push(DocTag::Return {
                description: rest.trim().to_string(),
            });
        } else if let Some(rest) = line_trimmed.strip_prefix("@throws") {
            let mut parts = rest.trim().splitn(2, ' ');
            let exception_type = parts.next().unwrap_or("").trim().to_string();
            let exception_desc = parts.next().unwrap_or("").trim().to_string();
            parsed_tags.push(DocTag::Throws {
                exception_type,
                description: exception_desc,
            });
        } else if let Some(rest) = line_trimmed.strip_prefix("@deprecated") {
            parsed_tags.push(DocTag::Deprecated {
                reason: rest.trim().to_string(),
            });
        } else {
            description_lines.push(line_trimmed);
        }
    }

    let summary = description_lines.first().copied().unwrap_or("").to_string();
    let description = description_lines.join("\n");

    ParsedDocComment {
        summary,
        description,
        tags: parsed_tags,
    }
}

fn assign_unique_filenames(types: &[DocumentedType], extension: &str) -> Vec<String> {
    let mut stem_counts: HashMap<String, usize> = HashMap::new();
    types
        .iter()
        .map(|doc_type| {
            let base_stem = format!(
                "{}_{}",
                doc_type.package_name.replace('.', "_"),
                sanitize_filename(&doc_type.name)
            );
            let occurrence = stem_counts.entry(base_stem.clone()).or_insert(0);
            *occurrence += 1;
            if *occurrence == 1 {
                format!("{base_stem}.{extension}")
            } else {
                format!("{base_stem}_{occurrence}.{extension}")
            }
        })
        .collect()
}

fn generate_markdown_docs(
    output_dir: &Path,
    project_name: &str,
    project_version: &str,
    project_description: &str,
    types: &[DocumentedType],
) -> Result<()> {
    let file_names = assign_unique_filenames(types, "md");
    let mut index_content = format!(
        "# {project_name} API Reference (v{project_version})\n\n{project_description}\n\n---\n\n## Packages and Types\n\n"
    );

    let mut grouped_packages: BTreeMap<String, Vec<(&DocumentedType, &str)>> = BTreeMap::new();
    for (documented_type, file_name) in types.iter().zip(file_names.iter()) {
        grouped_packages
            .entry(documented_type.package_name.clone())
            .or_default()
            .push((documented_type, file_name.as_str()));
    }

    for (package_name, package_types) in &grouped_packages {
        index_content.push_str(&format!("### Package `{package_name}`\n\n"));
        index_content.push_str("| Type | Kind | Summary |\n|:---|:---:|:---|\n");

        for (doc_type, file_name) in package_types {
            let summary_text = if doc_type.doc.summary.is_empty() {
                "*(No description provided)*"
            } else {
                &doc_type.doc.summary
            };
            index_content.push_str(&format!(
                "| [`{}`]({}) | `{}` | {} |\n",
                doc_type.name, file_name, doc_type.kind, summary_text
            ));
        }
        index_content.push('\n');
    }

    fs::write(output_dir.join("README.md"), index_content)
        .with_context(|| "[E0352] Failed to write README.md")?;

    for (doc_type, file_name) in types.iter().zip(file_names.iter()) {
        let mut type_page = format!(
            "# {} `{}`\n\n**Package:** `{}`  \n",
            capitalize(&doc_type.kind),
            doc_type.name,
            doc_type.package_name
        );

        if !doc_type.modifiers.is_empty() {
            type_page.push_str(&format!(
                "**Modifiers:** {}  \n",
                doc_type
                    .modifiers
                    .iter()
                    .map(|modifier_str| format!("`{modifier_str}`"))
                    .collect::<Vec<String>>()
                    .join(", ")
            ));
        }
        if let Some(ref base_class) = doc_type.extends_name {
            type_page.push_str(&format!("**Extends:** `{base_class}`  \n"));
        }
        if !doc_type.implements_names.is_empty() {
            type_page.push_str(&format!(
                "**Implements:** {}  \n",
                doc_type
                    .implements_names
                    .iter()
                    .map(|iface| format!("`{iface}`"))
                    .collect::<Vec<String>>()
                    .join(", ")
            ));
        }

        type_page.push_str("\n---\n\n## Overview\n\n");
        if doc_type.doc.description.is_empty() {
            type_page.push_str("*(No documentation provided)*\n\n");
        } else {
            type_page.push_str(&format!("{}\n\n", doc_type.doc.description));
        }

        if !doc_type.enum_variants.is_empty() {
            type_page.push_str("## Variants\n\n| Variant | Description |\n|:---|:---|\n");
            for (variant_name, variant_doc) in &doc_type.enum_variants {
                let desc = variant_doc.as_deref().unwrap_or("*(No description)*");
                type_page.push_str(&format!("| `{variant_name}` | {desc} |\n"));
            }
            type_page.push('\n');
        }

        if !doc_type.members.is_empty() {
            type_page.push_str("## Members\n\n");
            for member in &doc_type.members {
                type_page.push_str(&format!("### `{}`\n\n", member.signature));
                if !member.modifiers.is_empty() {
                    type_page.push_str(&format!(
                        "*Modifiers: {}*\n\n",
                        member
                            .modifiers
                            .iter()
                            .map(|modifier_str| format!("`{modifier_str}`"))
                            .collect::<Vec<String>>()
                            .join(", ")
                    ));
                }
                if !member.doc.description.is_empty() {
                    type_page.push_str(&format!("{}\n\n", member.doc.description));
                }

                let param_tags: Vec<&DocTag> = member
                    .doc
                    .tags
                    .iter()
                    .filter(|tag| matches!(tag, DocTag::Param { .. }))
                    .collect();

                if !param_tags.is_empty() {
                    type_page.push_str("**Parameters:**\n\n");
                    for tag in param_tags {
                        if let DocTag::Param { name, description } = tag {
                            type_page.push_str(&format!("* `{name}`: {description}\n"));
                        }
                    }
                    type_page.push('\n');
                }

                for tag in &member.doc.tags {
                    match tag {
                        DocTag::Return { description } => {
                            type_page.push_str(&format!("**Returns:** {description}\n\n"));
                        }
                        DocTag::Throws {
                            exception_type,
                            description,
                        } => {
                            type_page.push_str(&format!(
                                "**Throws `{exception_type}`:** {description}\n\n"
                            ));
                        }
                        DocTag::Deprecated { reason } => {
                            type_page
                                .push_str(&format!("> [!WARNING]\n> **Deprecated:** {reason}\n\n"));
                        }
                        _ => {}
                    }
                }
            }
        }

        fs::write(output_dir.join(file_name), type_page)
            .with_context(|| "[E0352] Failed to write type markdown documentation")?;
    }

    Ok(())
}

fn generate_html_docs(
    output_dir: &Path,
    project_name: &str,
    project_version: &str,
    project_description: &str,
    types: &[DocumentedType],
) -> Result<()> {
    let css_content = r#"
:root {
    --bg-primary: #121417;
    --bg-surface: #1a1d21;
    --bg-surface-elevated: #24282e;
    --border-color: #2f353d;
    --text-primary: #e6edf3;
    --text-muted: #8b949e;
    --accent: #58a6ff;
    --accent-hover: #79c0ff;
    --code-bg: #161b22;
    --badge-class: #3fb950;
    --badge-iface: #a371f7;
    --badge-enum: #f0883e;
    --badge-fn: #58a6ff;
}

body {
    margin: 0;
    padding: 0;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif;
    background-color: var(--bg-primary);
    color: var(--text-primary);
    display: flex;
    min-height: 100vh;
}

.sidebar {
    width: 280px;
    background-color: var(--bg-surface);
    border-right: 1px solid var(--border-color);
    padding: 24px 16px;
    box-sizing: border-box;
    position: sticky;
    top: 0;
    height: 100vh;
    overflow-y: auto;
}

.sidebar h2 {
    font-size: 1.1rem;
    margin-top: 0;
    color: var(--text-primary);
}

.sidebar .project-ver {
    font-size: 0.8rem;
    color: var(--text-muted);
    margin-bottom: 20px;
}

.sidebar .nav-group {
    margin-bottom: 20px;
}

.sidebar .nav-title {
    font-size: 0.8rem;
    text-transform: uppercase;
    color: var(--text-muted);
    letter-spacing: 0.05em;
    margin-bottom: 8px;
}

.sidebar ul {
    list-style: none;
    padding: 0;
    margin: 0;
}

.sidebar li {
    margin-bottom: 6px;
}

.sidebar a {
    color: var(--text-primary);
    text-decoration: none;
    font-size: 0.9rem;
    display: flex;
    align-items: center;
    gap: 8px;
}

.sidebar a:hover {
    color: var(--accent);
}

.content {
    flex: 1;
    padding: 40px 60px;
    max-width: 1000px;
}

h1 {
    font-size: 2rem;
    border-bottom: 1px solid var(--border-color);
    padding-bottom: 12px;
    margin-top: 0;
}

.badge {
    font-size: 0.75rem;
    padding: 2px 6px;
    border-radius: 4px;
    font-weight: 600;
    text-transform: uppercase;
}

.badge-class { background-color: rgba(63, 185, 80, 0.2); color: var(--badge-class); }
.badge-interface { background-color: rgba(163, 113, 247, 0.2); color: var(--badge-iface); }
.badge-enum { background-color: rgba(240, 136, 62, 0.2); color: var(--badge-enum); }
.badge-function { background-color: rgba(88, 166, 255, 0.2); color: var(--badge-fn); }

pre {
    background-color: var(--code-bg);
    border: 1px solid var(--border-color);
    border-radius: 6px;
    padding: 16px;
    overflow-x: auto;
    font-family: ui-monospace, SFMono-Regular, "SF Mono", Menlo, Consolas, monospace;
    font-size: 0.9rem;
}

table {
    width: 100%;
    border-collapse: collapse;
    margin: 20px 0;
}

th, td {
    padding: 10px 14px;
    text-align: left;
    border-bottom: 1px solid var(--border-color);
}

th {
    background-color: var(--bg-surface);
    color: var(--text-muted);
    font-weight: 600;
    font-size: 0.85rem;
}

.member-card {
    background-color: var(--bg-surface);
    border: 1px solid var(--border-color);
    border-radius: 8px;
    padding: 18px;
    margin-bottom: 20px;
}

.member-card h3 {
    margin-top: 0;
    font-size: 1.1rem;
    font-family: monospace;
}
"#;

    fs::write(output_dir.join("style.css"), css_content)
        .with_context(|| "[E0352] Failed to write style.css")?;

    let file_names = assign_unique_filenames(types, "html");
    let escaped_project_name = escape_html(project_name);
    let escaped_project_version = escape_html(project_version);
    let escaped_project_description = escape_html(project_description);

    let mut sidebar_html = String::new();
    let mut grouped_packages: BTreeMap<String, Vec<(&DocumentedType, &str)>> = BTreeMap::new();
    for (doc_type, file_name) in types.iter().zip(file_names.iter()) {
        grouped_packages
            .entry(doc_type.package_name.clone())
            .or_default()
            .push((doc_type, file_name.as_str()));
    }

    for (pkg_name, pkg_types) in &grouped_packages {
        sidebar_html.push_str(&format!(
            "<div class=\"nav-group\"><div class=\"nav-title\">{}</div><ul>",
            escape_html(pkg_name)
        ));
        for (doc_type, file_name) in pkg_types {
            let badge_label = doc_type
                .kind
                .chars()
                .next()
                .map(|ch| ch.to_string())
                .unwrap_or_default();
            sidebar_html.push_str(&format!(
                "<li><a href=\"{file_name}\"><span class=\"badge badge-{}\">{}</span>{}</a></li>",
                escape_html(&doc_type.kind),
                escape_html(&badge_label),
                escape_html(&doc_type.name)
            ));
        }
        sidebar_html.push_str("</ul></div>");
    }

    let index_html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <title>{escaped_project_name} API Documentation</title>
    <link rel="stylesheet" href="style.css">
</head>
<body>
    <div class="sidebar">
        <h2><a href="index.html" style="color: inherit; text-decoration: none;">{escaped_project_name}</a></h2>
        <div class="project-ver">v{escaped_project_version}</div>
        {sidebar_html}
    </div>
    <div class="content">
        <h1>{escaped_project_name} API Overview</h1>
        <p>{escaped_project_description}</p>
        <h2>Discovered Types</h2>
        <table>
            <thead>
                <tr>
                    <th>Type</th>
                    <th>Kind</th>
                    <th>Package</th>
                    <th>Description</th>
                </tr>
            </thead>
            <tbody>
                {}
            </tbody>
        </table>
    </div>
</body>
</html>"#,
        types
            .iter()
            .zip(file_names.iter())
            .map(|(doc_item, file_name)| {
                format!(
                    "<tr><td><a href=\"{file_name}\"><code>{}</code></a></td><td><span class=\"badge badge-{}\">{}</span></td><td><code>{}</code></td><td>{}</td></tr>",
                    escape_html(&doc_item.name),
                    escape_html(&doc_item.kind),
                    escape_html(&doc_item.kind),
                    escape_html(&doc_item.package_name),
                    if doc_item.doc.summary.is_empty() {
                        "—".to_string()
                    } else {
                        escape_html(&doc_item.doc.summary)
                    }
                )
            })
            .collect::<Vec<String>>()
            .join("\n")
    );

    fs::write(output_dir.join("index.html"), index_html)
        .with_context(|| "[E0352] Failed to write index.html")?;

    for (doc_type, file_name) in types.iter().zip(file_names.iter()) {
        let mut members_html = String::new();

        if !doc_type.enum_variants.is_empty() {
            members_html.push_str("<h2>Variants</h2><table><thead><tr><th>Variant</th><th>Description</th></tr></thead><tbody>");
            for (var_name, var_doc) in &doc_type.enum_variants {
                let escaped_desc = var_doc
                    .as_deref()
                    .map(escape_html)
                    .unwrap_or_else(|| "—".to_string());
                members_html.push_str(&format!(
                    "<tr><td><code>{}</code></td><td>{escaped_desc}</td></tr>",
                    escape_html(var_name)
                ));
            }
            members_html.push_str("</tbody></table>");
        }

        if !doc_type.members.is_empty() {
            members_html.push_str("<h2>Members</h2>");
            for member in &doc_type.members {
                let tags_html = format_tags_html(&member.doc.tags);
                let modifiers_html = if member.modifiers.is_empty() {
                    String::new()
                } else {
                    format!(
                        "<p><strong>Modifiers:</strong> {}</p>",
                        member
                            .modifiers
                            .iter()
                            .map(|modifier_str| format!(
                                "<code>{}</code>",
                                escape_html(modifier_str)
                            ))
                            .collect::<Vec<String>>()
                            .join(" ")
                    )
                };

                let escaped_desc = if member.doc.description.is_empty() {
                    "—".to_string()
                } else {
                    escape_html(&member.doc.description)
                };

                members_html.push_str(&format!(
                    r#"<div class="member-card">
                        <h3>{}</h3>
                        {modifiers_html}
                        <p>{}</p>
                        {tags_html}
                    </div>"#,
                    escape_html(&member.signature),
                    escaped_desc
                ));
            }
        }

        let type_tags_html = format_tags_html(&doc_type.doc.tags);

        let mut type_meta_html = String::new();
        if !doc_type.modifiers.is_empty() {
            type_meta_html.push_str(&format!(
                "<p><strong>Modifiers:</strong> {}</p>",
                doc_type
                    .modifiers
                    .iter()
                    .map(|modifier_str| format!("<code>{}</code>", escape_html(modifier_str)))
                    .collect::<Vec<String>>()
                    .join(" ")
            ));
        }
        if let Some(ref base_class) = doc_type.extends_name {
            type_meta_html.push_str(&format!(
                "<p><strong>Extends:</strong> <code>{}</code></p>",
                escape_html(base_class)
            ));
        }
        if !doc_type.implements_names.is_empty() {
            type_meta_html.push_str(&format!(
                "<p><strong>Implements:</strong> {}</p>",
                doc_type
                    .implements_names
                    .iter()
                    .map(|iface| format!("<code>{}</code>", escape_html(iface)))
                    .collect::<Vec<String>>()
                    .join(", ")
            ));
        }

        let escaped_type_desc = if doc_type.doc.description.is_empty() {
            "—".to_string()
        } else {
            escape_html(&doc_type.doc.description)
        };

        let type_html = format!(
            r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <title>{} - {escaped_project_name}</title>
    <link rel="stylesheet" href="style.css">
</head>
<body>
    <div class="sidebar">
        <h2><a href="index.html" style="color: inherit; text-decoration: none;">{escaped_project_name}</a></h2>
        <div class="project-ver">v{escaped_project_version}</div>
        {sidebar_html}
    </div>
    <div class="content">
        <h1><span class="badge badge-{}">{}</span> {}</h1>
        <p><strong>Package:</strong> <code>{}</code></p>
        {type_meta_html}
        <p>{}</p>
        {type_tags_html}
        {members_html}
    </div>
</body>
</html>"#,
            escape_html(&doc_type.name),
            escape_html(&doc_type.kind),
            escape_html(&doc_type.kind),
            escape_html(&doc_type.name),
            escape_html(&doc_type.package_name),
            escaped_type_desc
        );

        fs::write(output_dir.join(file_name), type_html)
            .with_context(|| "[E0352] Failed to write type HTML documentation")?;
    }

    Ok(())
}

fn format_tags_html(tags: &[DocTag]) -> String {
    let mut tags_html = String::new();
    for tag in tags {
        match tag {
            DocTag::Param { name, description } => {
                tags_html.push_str(&format!(
                    "<li><strong><code>{}</code></strong>: {}</li>",
                    escape_html(name),
                    escape_html(description)
                ));
            }
            DocTag::Return { description } => {
                tags_html.push_str(&format!(
                    "<li><strong>Returns</strong>: {}</li>",
                    escape_html(description)
                ));
            }
            DocTag::Throws {
                exception_type,
                description,
            } => {
                tags_html.push_str(&format!(
                    "<li><strong>Throws <code>{}</code></strong>: {}</li>",
                    escape_html(exception_type),
                    escape_html(description)
                ));
            }
            DocTag::Deprecated { reason } => {
                tags_html.push_str(&format!(
                    "<li style=\"color: #f85149;\"><strong>Deprecated</strong>: {}</li>",
                    escape_html(reason)
                ));
            }
        }
    }
    if tags_html.is_empty() {
        tags_html
    } else {
        format!("<ul>{tags_html}</ul>")
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        None => String::new(),
        Some(first_char) => first_char.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

pub(crate) fn open_in_browser(file_path: &Path) {
    open_target_in_browser(&file_path.to_string_lossy());
}

pub(crate) fn open_target_in_browser(target: &str) {
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(target).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", target])
            .spawn();
    }
}

fn escape_html(input_text: &str) -> String {
    let mut escaped_string = String::with_capacity(input_text.len());
    for character in input_text.chars() {
        match character {
            '<' => escaped_string.push_str("&lt;"),
            '>' => escaped_string.push_str("&gt;"),
            '&' => escaped_string.push_str("&amp;"),
            '"' => escaped_string.push_str("&quot;"),
            '\'' => escaped_string.push_str("&#39;"),
            other_character => escaped_string.push(other_character),
        }
    }
    escaped_string
}

fn sanitize_filename(type_name: &str) -> String {
    type_name.replace(['<', '>', ':', '"', '/', '\\', '|', '?', '*'], "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_escape_html_entities() {
        assert_eq!(escape_html("List<T>"), "List&lt;T&gt;");
        assert_eq!(
            escape_html("Map<string, int32>"),
            "Map&lt;string, int32&gt;"
        );
        assert_eq!(
            escape_html("a & b < c > d \"quoted\" 'single'"),
            "a &amp; b &lt; c &gt; d &quot;quoted&quot; &#39;single&#39;"
        );
    }

    #[test]
    fn test_html_docs_escapes_generic_signatures() {
        let temp_directory = tempfile::tempdir().expect("create temp dir");
        let output_directory = temp_directory.path().join("docs");
        std::fs::create_dir_all(&output_directory).expect("create docs dir");

        let test_type = DocumentedType {
            package_name: "test_pkg".to_string(),
            name: "Container<T>".to_string(),
            kind: "class".to_string(),
            modifiers: vec!["public".to_string()],
            extends_name: None,
            implements_names: Vec::new(),
            doc: ParsedDocComment {
                summary: "Generic container <T>".to_string(),
                description: "Holds items of type List<T>".to_string(),
                tags: vec![
                    DocTag::Param {
                        name: "initial_item".to_string(),
                        description: "Initial value of type Option<T>".to_string(),
                    },
                    DocTag::Throws {
                        exception_type: "Error<string>".to_string(),
                        description: "When item is invalid".to_string(),
                    },
                ],
            },
            members: vec![DocumentedMember {
                name: "get_items".to_string(),
                kind: "method".to_string(),
                signature: "List<T> get_items<U>(mapper: Func<T, U>)".to_string(),
                modifiers: vec!["public".to_string()],
                doc: ParsedDocComment {
                    summary: "Returns list".to_string(),
                    description: "Returns List<T> mapped items".to_string(),
                    tags: Vec::new(),
                },
            }],
            enum_variants: Vec::new(),
        };

        generate_html_docs(
            &output_directory,
            "test_project",
            "1.0.0",
            "Test description with <generic> tags",
            &[test_type],
        )
        .expect("generate_html_docs must succeed");

        let index_content =
            std::fs::read_to_string(output_directory.join("index.html")).expect("read index.html");
        assert!(index_content.contains("Container&lt;T&gt;"));
        assert!(index_content.contains("Generic container &lt;T&gt;"));
        assert!(!index_content.contains("<T>"));

        let type_content =
            std::fs::read_to_string(output_directory.join("test_pkg_Container_T_.html"))
                .expect("read type html");
        assert!(type_content.contains("Container&lt;T&gt;"));
        assert!(
            type_content.contains("List&lt;T&gt; get_items&lt;U&gt;(mapper: Func&lt;T, U&gt;)")
        );
        assert!(type_content.contains("Option&lt;T&gt;"));
        assert!(type_content.contains("Error&lt;string&gt;"));
        assert!(!type_content.contains("<T>"));
    }

    #[test]
    fn test_multiline_block_doc_comment_preserves_order() {
        let source = r#"
/**
 * First summary line.
 * Second detail line.
 * Third detail line.
 * @param count The item count
 * @return Total items
 */
public int32 compute(int32 count) {
    return count;
}
"#;
        let fn_offset = source.find("public int32 compute").expect("find fn");
        let extracted =
            extract_preceding_doc_comment(source, Span::new(0, fn_offset as u32, fn_offset as u32));
        let parsed = parse_doc_comment_text(&extracted);

        assert_eq!(parsed.summary, "First summary line.");
        assert_eq!(
            parsed.description,
            "First summary line.\nSecond detail line.\nThird detail line."
        );
        assert_eq!(
            parsed.tags,
            vec![
                DocTag::Param {
                    name: "count".to_string(),
                    description: "The item count".to_string(),
                },
                DocTag::Return {
                    description: "Total items".to_string(),
                },
            ]
        );
    }

    #[test]
    fn test_overloaded_top_level_functions_get_unique_files() {
        let temp_directory = tempfile::tempdir().expect("create temp dir");
        let src_dir = temp_directory.path().join("src");
        std::fs::create_dir_all(&src_dir).expect("create src dir");

        let source_code = r#"
package math.ops;

/**
 * Adds two integers.
 */
public int32 add(int32 left, int32 right) {
    return left + right;
}

/**
 * Adds two floats.
 */
public float64 add(float64 left, float64 right) {
    return left + right;
}
"#;
        let file_path = src_dir.join("add.slx");
        std::fs::write(&file_path, source_code).expect("write source");

        let html_out = temp_directory.path().join("docs_html");
        execute_doc(DocArgs {
            path: temp_directory.path().to_path_buf(),
            output: html_out.clone(),
            format: "html".to_string(),
            open: false,
            profile: None,
        })
        .expect("execute_doc html must succeed");

        let first_html =
            std::fs::read_to_string(html_out.join("math_ops_add.html")).expect("read first html");
        let second_html = std::fs::read_to_string(html_out.join("math_ops_add_2.html"))
            .expect("read second html");
        assert!(first_html.contains("Adds two integers."));
        assert!(second_html.contains("Adds two floats."));

        let index_html =
            std::fs::read_to_string(html_out.join("index.html")).expect("read index.html");
        assert!(index_html.contains("math_ops_add.html"));
        assert!(index_html.contains("math_ops_add_2.html"));

        let md_out = temp_directory.path().join("docs_md");
        execute_doc(DocArgs {
            path: temp_directory.path().to_path_buf(),
            output: md_out.clone(),
            format: "markdown".to_string(),
            open: false,
            profile: None,
        })
        .expect("execute_doc markdown must succeed");

        let first_md =
            std::fs::read_to_string(md_out.join("math_ops_add.md")).expect("read first md");
        let second_md =
            std::fs::read_to_string(md_out.join("math_ops_add_2.md")).expect("read second md");
        assert!(first_md.contains("Adds two integers."));
        assert!(second_md.contains("Adds two floats."));

        let readme_md = std::fs::read_to_string(md_out.join("README.md")).expect("read README.md");
        assert!(readme_md.contains("math_ops_add.md"));
        assert!(readme_md.contains("math_ops_add_2.md"));
    }

    #[test]
    fn test_manifest_file_path_and_file_sources_and_ast_details() {
        let temp_directory = tempfile::tempdir().expect("create temp dir");
        let manifest_path = temp_directory.path().join("manifest.yaml");
        let manifest_yaml = r#"
configuration:
  name: doc-test-proj
  version: 0.2.0
  description: Manifest file test
profiles:
  release:
    sources:
      - lib/entry.slx
"#;
        std::fs::write(&manifest_path, manifest_yaml).expect("write manifest");

        let lib_dir = temp_directory.path().join("lib");
        std::fs::create_dir_all(&lib_dir).expect("create lib dir");
        let solix_source = r#"
package demo.core;

public interface IBase {
    public void ping();
}

public interface IChild<T> extends IBase {
    public T get_value();
}

public class Box<T> extends Object implements IChild<T> {
    public ~Box() {}
    public Box<T> operator+(Box<T> other) {
        return this;
    }
    public T get_value() {
        return null;
    }
}
"#;
        std::fs::write(lib_dir.join("entry.slx"), solix_source).expect("write entry.slx");

        let html_out = temp_directory.path().join("out_html");
        execute_doc(DocArgs {
            path: manifest_path,
            output: html_out.clone(),
            format: "html".to_string(),
            open: false,
            profile: None,
        })
        .expect("execute_doc with manifest file path must succeed");

        let iface_html = std::fs::read_to_string(html_out.join("demo_core_IChild_T_.html"))
            .expect("read IChild<T> html");
        assert!(iface_html.contains("IChild&lt;T&gt;"));
        assert!(iface_html.contains("<strong>Extends:</strong> <code>IBase</code>"));
        assert!(iface_html.contains("<strong>Modifiers:</strong> <code>public</code>"));

        let box_html = std::fs::read_to_string(html_out.join("demo_core_Box_T_.html"))
            .expect("read Box<T> html");
        assert!(box_html.contains("~Box()"));
        assert!(box_html.contains("operator+(Box&lt;T&gt; other)"));
        assert!(box_html.contains("<strong>Extends:</strong> <code>Object</code>"));
        assert!(box_html.contains("<strong>Implements:</strong> <code>IChild&lt;T&gt;</code>"));
    }

    #[cfg(unix)]
    #[test]
    fn test_collect_solix_sources_ignores_circular_symlinks() {
        let temp_directory = tempfile::tempdir().expect("create temp dir");
        let src_dir = temp_directory.path().join("src");
        let nested_dir = src_dir.join("nested");
        std::fs::create_dir_all(&nested_dir).expect("create nested dir");
        std::fs::write(src_dir.join("main.slx"), "public void main() {}").expect("write slx");

        std::os::unix::fs::symlink(&src_dir, nested_dir.join("loop_back"))
            .expect("create circular symlink");

        let mut discovered = Vec::new();
        let mut visited = HashSet::new();
        collect_solix_sources(&src_dir, &mut discovered, &mut visited)
            .expect("collect_solix_sources must not overflow on circular symlinks");
        assert_eq!(discovered.len(), 1);
    }
}
