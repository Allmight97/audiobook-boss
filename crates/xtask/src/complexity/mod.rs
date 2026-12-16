mod allowlist;
#[cfg(test)]
mod complexity_tests;

use std::{fs, path::Path};

use clap::{ArgMatches, Command};
use syn::{
    visit::{self, Visit},
    Attribute, BinOp, Block, Expr, Ident,
};
use walkdir::WalkDir;

use crate::Result;

const LIMIT: usize = 20;

struct Exemption {
    path: &'static str,
    function: &'static str,
    ceiling: usize,
    reason: &'static str,
}

#[derive(Default)]
struct Scores {
    current: usize,
    functions: Vec<(String, usize)>,
}

fn test_only(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg") && attr.parse_args::<Ident>().is_ok_and(|id| id == "test")
    })
}

impl Scores {
    fn measure(&mut self, name: &Ident, block: &Block) {
        let outer = std::mem::replace(&mut self.current, 1);
        self.visit_block(block);
        self.functions.push((name.to_string(), self.current));
        self.current = outer;
    }
}

impl<'ast> Visit<'ast> for Scores {
    fn visit_file(&mut self, file: &'ast syn::File) {
        if !test_only(&file.attrs) {
            visit::visit_file(self, file);
        }
    }

    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        if !test_only(&item.attrs) {
            visit::visit_item_mod(self, item);
        }
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        if !test_only(&item.attrs) {
            visit::visit_item_impl(self, item);
        }
    }

    fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
        if !test_only(&item.attrs) {
            visit::visit_item_trait(self, item);
        }
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        if !test_only(&item.attrs) {
            self.measure(&item.sig.ident, &item.block);
        }
    }

    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        if !test_only(&item.attrs) {
            self.measure(&item.sig.ident, &item.block);
        }
    }

    fn visit_trait_item_fn(&mut self, item: &'ast syn::TraitItemFn) {
        if let Some(block) = &item.default {
            if !test_only(&item.attrs) {
                self.measure(&item.sig.ident, block);
            }
        }
    }

    fn visit_expr(&mut self, expr: &'ast Expr) {
        if matches!(
            expr,
            Expr::If(_) | Expr::While(_) | Expr::ForLoop(_) | Expr::Loop(_) | Expr::Try(_)
        ) || matches!(expr, Expr::Binary(binary) if matches!(binary.op, BinOp::And(_) | BinOp::Or(_)))
        {
            self.current += 1;
        }
        visit::visit_expr(self, expr);
    }

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        if !test_only(&arm.attrs) {
            self.current += 1 + usize::from(matches!(arm.pat, syn::Pat::Guard(_)));
            visit::visit_arm(self, arm);
        }
    }
}

fn production(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "rs")
        && !path.iter().any(|part| part == "test_cases")
        && path.file_name().is_some_and(|name| {
            let name = name.to_string_lossy();
            name != "tests.rs" && !name.ends_with("_tests.rs")
        })
}

fn scan(root: &Path) -> Result<Vec<(String, String, usize)>> {
    let mut results = Vec::new();
    for entry in fs::read_dir(root.join("crates"))? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let src = entry.path().join("src");
        if !src.try_exists()? {
            continue;
        }
        for entry in WalkDir::new(src) {
            let entry = entry?;
            let path = entry.path().strip_prefix(root)?;
            if !entry.file_type().is_file() || !production(path) {
                continue;
            }
            let source =
                fs::read_to_string(entry.path()).map_err(|e| format!("{}: {e}", path.display()))?;
            let file = syn::parse_file(&source).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut scores = Scores::default();
            scores.visit_file(&file);
            for (name, score) in scores.functions {
                results.push((path.display().to_string(), name, score));
            }
        }
    }
    Ok(results)
}

fn check(results: &[(String, String, usize)], exemptions: &[Exemption]) -> Result<()> {
    let mut errors = Vec::new();
    let mut used = vec![false; exemptions.len()];
    for (path, name, score) in results {
        if *score <= LIMIT {
            continue;
        }
        match exemptions
            .iter()
            .enumerate()
            .find(|(_, e)| e.path == path && e.function == name)
        {
            Some((i, e)) => {
                if used[i] {
                    errors.push(format!("{path}:{name} ambiguous exemption"));
                }
                used[i] = true;
                if *score > e.ceiling {
                    errors.push(format!(
                        "{path}:{name} complexity {score} exceeds ceiling {} ({})",
                        e.ceiling, e.reason
                    ));
                }
            }
            None => errors.push(format!("{path}:{name} complexity {score} exceeds {LIMIT}")),
        }
    }
    for (e, used) in exemptions.iter().zip(used) {
        if !used {
            errors.push(format!(
                "{}:{} stale exemption: missing or at most {LIMIT}",
                e.path, e.function
            ));
        }
    }
    errors.sort();
    if !errors.is_empty() {
        return Err(errors.join("\n").into());
    }
    Ok(())
}

pub fn cli() -> Command {
    Command::new("check-complexity").about("Check Rust AST branch complexity")
}

pub fn run(root: &Path, _matches: &ArgMatches) -> Result<()> {
    check(&scan(root)?, allowlist::EXEMPTIONS)
}
