//! What a module offers to the code that uses it, so that an update cannot
//! quietly take some of it away.
use std::collections::{BTreeMap, BTreeSet};

use quote::ToTokens;
use syn::{Fields, ImplItem, Item, Signature, TraitItem, Type, Visibility};

/// Each public thing by name, with the shape callers depend on.
type Api = BTreeMap<String, String>;

fn text(t: &impl ToTokens) -> String {
    t.to_token_stream().to_string()
}

fn public(v: &Visibility) -> bool {
    matches!(v, Visibility::Public(_))
}

/// A signature without argument names, which callers never write.
fn shape(sig: &Signature) -> String {
    let mut sig = sig.clone();
    for input in &mut sig.inputs {
        if let syn::FnArg::Typed(arg) = input {
            *arg.pat = syn::parse_quote!(_);
        }
    }
    text(&sig)
}

fn name_of(ty: &Type) -> String {
    match ty {
        Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default(),
        other => text(other),
    }
}

fn fields(api: &mut Api, owner: &str, fields: &Fields, all: bool) {
    for (i, f) in fields.iter().enumerate() {
        if all || public(&f.vis) {
            let name = f.ident.as_ref().map(ToString::to_string).unwrap_or_else(|| i.to_string());
            api.insert(format!("{owner}.{name}"), text(&f.ty));
        }
    }
}

fn derives(api: &mut Api, owner: &str, attrs: &[syn::Attribute]) {
    for attr in attrs.iter().filter(|a| a.path().is_ident("derive")) {
        // A derive list that does not parse would not have compiled.
        let _ = attr.parse_nested_meta(|m| {
            if let Some(last) = m.path.segments.last() {
                api.insert(format!("impl {} for {owner}", last.ident), String::new());
            }
            Ok(())
        });
    }
}

fn used(api: &mut Api, prefix: &str, tree: &syn::UseTree, from: &str) {
    match tree {
        syn::UseTree::Path(p) => used(api, prefix, &p.tree, &format!("{from}{}::", p.ident)),
        syn::UseTree::Name(n) => drop(api.insert(format!("{prefix}{}", n.ident), format!("{from}{}", n.ident))),
        syn::UseTree::Rename(r) => drop(api.insert(format!("{prefix}{}", r.rename), format!("{from}{}", r.ident))),
        syn::UseTree::Glob(_) => drop(api.insert(format!("{prefix}{from}*"), String::new())),
        syn::UseTree::Group(g) => g.items.iter().for_each(|t| used(api, prefix, t, from)),
    }
}

/// `types` collects the public type names, so that impls of private types are
/// left out.
fn walk(items: &[Item], prefix: &str, api: &mut Api, types: &mut BTreeSet<String>) {
    for item in items {
        match item {
            Item::Fn(f) if public(&f.vis) => drop(api.insert(format!("{prefix}{}", f.sig.ident), shape(&f.sig))),
            Item::Const(c) if public(&c.vis) => drop(api.insert(format!("{prefix}{}", c.ident), text(&c.ty))),
            Item::Static(s) if public(&s.vis) => drop(api.insert(format!("{prefix}{}", s.ident), text(&s.ty))),
            Item::Type(t) if public(&t.vis) => drop(api.insert(format!("{prefix}{}", t.ident), format!("{} = {}", text(&t.generics), text(&t.ty)))),
            Item::Use(u) if public(&u.vis) => used(api, prefix, &u.tree, ""),
            Item::Struct(s) if public(&s.vis) => {
                let name = format!("{prefix}{}", s.ident);
                types.insert(s.ident.to_string());
                api.insert(name.clone(), text(&s.generics));
                fields(api, &name, &s.fields, false);
                derives(api, &s.ident.to_string(), &s.attrs);
            }
            Item::Enum(e) if public(&e.vis) => {
                let name = format!("{prefix}{}", e.ident);
                types.insert(e.ident.to_string());
                api.insert(name.clone(), text(&e.generics));
                for v in &e.variants {
                    let variant = format!("{name}::{}", v.ident);
                    api.insert(variant.clone(), String::new());
                    fields(api, &variant, &v.fields, true);
                }
                derives(api, &e.ident.to_string(), &e.attrs);
            }
            Item::Trait(t) if public(&t.vis) => {
                let name = format!("{prefix}{}", t.ident);
                api.insert(name.clone(), text(&t.generics));
                for i in &t.items {
                    match i {
                        TraitItem::Fn(f) => drop(api.insert(format!("{name}::{}", f.sig.ident), shape(&f.sig))),
                        TraitItem::Const(c) => drop(api.insert(format!("{name}::{}", c.ident), text(&c.ty))),
                        TraitItem::Type(a) => drop(api.insert(format!("{name}::{}", a.ident), String::new())),
                        _ => {}
                    }
                }
            }
            Item::Mod(m) if public(&m.vis) => {
                api.insert(format!("{prefix}{}", m.ident), String::new());
                if let Some((_, inner)) = &m.content {
                    walk(inner, &format!("{prefix}{}::", m.ident), api, types);
                }
            }
            _ => {}
        }
    }
}

fn impls(items: &[Item], api: &mut Api, types: &BTreeSet<String>) {
    for item in items {
        match item {
            Item::Impl(i) => {
                let owner = name_of(&i.self_ty);
                if !types.contains(&owner) {
                    continue;
                }
                if let Some((_, path, _)) = &i.trait_ {
                    api.insert(format!("impl {} for {owner}", text(path)), String::new());
                    continue;
                }
                for member in &i.items {
                    match member {
                        ImplItem::Fn(f) if public(&f.vis) => drop(api.insert(format!("{owner}::{}", f.sig.ident), shape(&f.sig))),
                        ImplItem::Const(c) if public(&c.vis) => drop(api.insert(format!("{owner}::{}", c.ident), text(&c.ty))),
                        _ => {}
                    }
                }
            }
            Item::Mod(m) => {
                if let Some((_, inner)) = &m.content {
                    impls(inner, api, types);
                }
            }
            _ => {}
        }
    }
}

fn api(code: &str) -> Result<Api, String> {
    let file = syn::parse_file(code).map_err(|e| e.to_string())?;
    let (mut api, mut types) = (Api::new(), BTreeSet::new());
    walk(&file.items, "", &mut api, &mut types);
    impls(&file.items, &mut api, &types);
    Ok(api)
}

/// What `old` offered that `new` does not, or offers differently. Additions are
/// not listed.
pub fn lost(old: &str, new: &str) -> Result<Vec<String>, String> {
    let (old, new) = (api(old)?, api(new)?);
    Ok(old
        .iter()
        .filter_map(|(name, shape)| match new.get(name) {
            None => Some(format!("{name} (removed)")),
            Some(now) if now != shape => Some(format!("{name} (changed)")),
            _ => None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "
        #[derive(Default)]
        pub struct Player { pub volume: f32, secret: u8 }
        impl Player {
            pub fn play(&mut self, id: u64) {}
            fn helper(&self) {}
        }
        pub enum State { Playing, Stopped }
        pub fn show(title: &str) {}
    ";

    #[test]
    fn additions_and_private_changes_are_allowed() {
        let new = "
            #[derive(Default, Clone)]
            pub struct Player { pub volume: f32, other: u16, pub speed: f32 }
            impl Player {
                pub fn play(&mut self, track: u64) { let _ = track; }
                pub fn stop(&mut self) {}
            }
            pub enum State { Playing, Stopped, Paused }
            pub fn show(heading: &str) {}
            pub fn show_with(title: &str, hint: &str) {}
        ";
        assert!(lost(OLD, new).unwrap().is_empty());
    }

    #[test]
    fn removals_and_changed_shapes_are_listed() {
        let new = "
            pub struct Player { pub volume: f64 }
            impl Player { pub(crate) fn play(&mut self, id: u64) {} }
            pub enum State { Playing }
            pub fn show(title: &str, hint: &str) {}
        ";
        assert_eq!(
            lost(OLD, new).unwrap(),
            [
                "Player.volume (changed)",
                "Player::play (removed)",
                "State::Stopped (removed)",
                "impl Default for Player (removed)",
                "show (changed)",
            ]
        );
    }
}
