//! Procedural macros for the local-server bridge that replaces Tauri's IPC.
//!
//! `#[command]` leaves the original function untouched and generates a
//! companion `__cmd__<name>` function that pulls each argument out of a JSON
//! object (camelCase keys, same as Tauri) or from the bridge itself, calls the
//! original function and serialises the result.
//!
//! `generate_handler![a, b::c]` builds a lookup function from command name to
//! those generated companions.

use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{
    parse_macro_input, punctuated::Punctuated, FnArg, ItemFn, Pat, Path, Token, Type,
};

fn to_camel(s: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for (i, c) in s.chars().enumerate() {
        if c == '_' && i > 0 {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

fn last_ident(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    }
}

fn owned_type(ty: &Type) -> proc_macro2::TokenStream {
    if let Type::Path(p) = ty {
        if p.path.is_ident("str") {
            return quote!(::std::string::String);
        }
        if p.path.is_ident("Path") || p.path.segments.last().map(|s| s.ident == "Path").unwrap_or(false) {
            return quote!(::std::path::PathBuf);
        }
    }
    if let Type::Slice(s) = ty {
        let elem = &s.elem;
        return quote!(::std::vec::Vec<#elem>);
    }
    quote!(#ty)
}

#[proc_macro_attribute]
pub fn command(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let func = parse_macro_input!(item as ItemFn);
    let name = &func.sig.ident;
    let vis = &func.vis;
    let wrapper = format_ident!("__cmd__{}", name);
    let is_async = func.sig.asyncness.is_some();

    let mut prelude = Vec::new();
    let mut call_args = Vec::new();

    for (i, input) in func.sig.inputs.iter().enumerate() {
        let pat_type = match input {
            FnArg::Typed(t) => t,
            FnArg::Receiver(_) => panic!("#[command] does not support methods"),
        };
        let arg_name = match &*pat_type.pat {
            Pat::Ident(pi) => pi.ident.to_string(),
            _ => panic!("#[command] arguments must be simple identifiers"),
        };
        let key = to_camel(arg_name.trim_start_matches('_'));
        let var = format_ident!("__arg{}", i);
        let ty = &*pat_type.ty;

        match last_ident(ty).as_deref() {
            Some("State") => {
                prelude.push(quote! { let #var = ::bridge::State::from_bridge(&__bridge); });
                call_args.push(quote!(#var));
            }
            Some("Window") | Some("WebviewWindow") | Some("AppHandle") | Some("Bridge") => {
                prelude.push(quote! { let #var = __bridge.clone(); });
                call_args.push(quote!(#var));
            }
            _ => {
                if let Type::Reference(r) = ty {
                    let owned = owned_type(&r.elem);
                    prelude.push(quote! { let #var: #owned = ::bridge::__arg(&__args, #key)?; });
                    call_args.push(quote!(&#var));
                } else {
                    prelude.push(quote! { let #var: #ty = ::bridge::__arg(&__args, #key)?; });
                    call_args.push(quote!(#var));
                }
            }
        }
    }

    let call = if is_async {
        quote! { #name(#(#call_args),*).await }
    } else {
        quote! { #name(#(#call_args),*) }
    };

    let expanded = quote! {
        #func

        #[doc(hidden)]
        #[allow(non_snake_case, unused_variables, clippy::all)]
        #vis fn #wrapper(
            __bridge: ::bridge::Bridge,
            __args: ::bridge::serde_json::Value,
        ) -> ::bridge::CmdFuture {
            ::std::boxed::Box::pin(async move {
                #(#prelude)*
                let __result = #call;
                ::bridge::IntoCmdResult::into_cmd_result(__result)
            })
        }
    };
    expanded.into()
}

#[proc_macro]
pub fn generate_handler(input: TokenStream) -> TokenStream {
    let paths = parse_macro_input!(input with Punctuated::<Path, Token![,]>::parse_terminated);
    let mut arms = Vec::new();
    let mut names = Vec::new();
    for path in paths {
        let mut wrapped = path.clone();
        let last = wrapped.segments.last_mut().expect("empty path");
        let name = last.ident.to_string();
        last.ident = format_ident!("__cmd__{}", last.ident);
        arms.push(quote! { #name => ::std::option::Option::Some(#wrapped as ::bridge::CmdFn), });
        names.push(name);
    }
    let expanded = quote! {
        |__name: &str| -> ::std::option::Option<::bridge::CmdFn> {
            match __name {
                #(#arms)*
                _ => ::std::option::Option::None,
            }
        }
    };
    expanded.into()
}
