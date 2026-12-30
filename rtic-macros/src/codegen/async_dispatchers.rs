use crate::syntax::ast::App;
use crate::{
    analyze::Analysis,
    codegen::{
        bindings::{async_entry, handler_config, interrupt_entry, interrupt_exit, interrupt_mod},
        util,
    },
};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

/// Generates task dispatchers
pub fn codegen(app: &App, analysis: &Analysis) -> TokenStream2 {
    let mut items = vec![];

    let interrupts = &analysis.interrupts;

    // Generate executor definition and priority in global scope
    for (name, task) in app.software_tasks.iter() {
        items.push(util::executor_decl(name, &task.cfgs));
    }

    for (&level, channel) in &analysis.channels {
        let mut stmts = vec![];

        let dispatcher_name = if level > 0 {
            util::suffixed(&interrupts.get(&level).expect("UNREACHABLE").0.to_string())
        } else {
            util::zero_prio_dispatcher_ident()
        };

        let pend_interrupt = if level > 0 {
            let int_mod = interrupt_mod(app);

            quote!(rtic::export::pend(#int_mod::#dispatcher_name);)
        } else {
            // For 0 priority tasks we don't need to pend anything
            quote!()
        };

        let use_bitmask = (2..=32).contains(&channel.tasks.len());
        let mask_ident = util::ready_mask_ident(level);

        if use_bitmask {
            items.push(quote!(
                #[allow(non_upper_case_globals)]
                #[doc(hidden)]
                static #mask_ident: rtic::export::atomic::AtomicU32 =
                    rtic::export::atomic::AtomicU32::new(0);
            ));
        }

        for (idx, name) in channel.tasks.iter().enumerate() {
            let task = &app.software_tasks[name];
            let cfgs = &task.cfgs;
            let exec = util::executor_expr(name);

            if use_bitmask {
                let bit = idx as u32;
                stmts.push(quote!(
                    #(#cfgs)*
                    #bit => {
                        #exec.poll_ready(|| {
                            #mask_ident.fetch_or(1u32 << #bit, rtic::export::atomic::Ordering::Release);
                            #pend_interrupt
                        });
                    }
                ));
            } else {
                stmts.push(quote!(
                    #(#cfgs)*
                    #exec.poll(|| {
                        #exec.set_pending();
                        #pend_interrupt
                    });
                ));
            }
        }

        let dispatch_body = if use_bitmask {
            quote!(
                if #mask_ident.load(rtic::export::atomic::Ordering::Relaxed) != 0 {
                    let mut __rtic_ready = #mask_ident.swap(0, rtic::export::atomic::Ordering::AcqRel);
                    while __rtic_ready != 0 {
                        let __rtic_idx = __rtic_ready.trailing_zeros();
                        __rtic_ready &= __rtic_ready - 1;
                        match __rtic_idx {
                            #(#stmts)*
                            _ => {}
                        }
                    }
                }
            )
        } else {
            quote!(#(#stmts)*)
        };

        if level > 0 {
            let doc = format!("Interrupt handler to dispatch async tasks at priority {level}");
            let attribute = &interrupts.get(&level).expect("UNREACHABLE").1.attrs;
            let entry_stmts = interrupt_entry(app, analysis);
            let exit_stmts = interrupt_exit(app, analysis);
            let async_entry_stmts = async_entry(app, analysis, dispatcher_name.clone());
            let config = handler_config(app, analysis, dispatcher_name.clone());
            items.push(quote!(
                #[allow(non_snake_case)]
                #[doc = #doc]
                #[no_mangle]
                #(#attribute)*
                #(#config)*
                unsafe fn #dispatcher_name() {
                    #(#entry_stmts)*
                    #(#async_entry_stmts)*

                    /// The priority of this interrupt handler
                    const PRIORITY: u8 = #level;

                    rtic::export::run(PRIORITY, || {
                        #dispatch_body
                    });

                    #(#exit_stmts)*
                }
            ));
        } else {
            items.push(quote!(
                #[allow(non_snake_case)]
                unsafe fn #dispatcher_name() -> ! {
                    loop {
                        #dispatch_body
                    }
                }
            ));
        }
    }

    quote!(#(#items)*)
}
