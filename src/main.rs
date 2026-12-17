#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod benchmark;
mod branding;
#[cfg(windows)]
mod camera;
mod compose;
mod flow;
mod media;
mod motion;
mod notifications;
#[cfg(windows)]
mod player;
mod preferences;
mod prepare;
mod regional;
#[cfg(windows)]
mod trim;
mod ui;
mod viewer;
mod virtual_list;

use app::*;

fn main() -> iced::Result {
    #[cfg(windows)]
    branding::set_app_id();

    // Composition root. No service implementation is referenced in app or ui.
    let service: chat_service::Service = if cfg!(debug_assertions) {
        std::sync::Arc::new(local_service::LocalService::default())
    } else {
        std::sync::Arc::new(local_service::SignedOut)
    };
    let (account, list) = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let account = Account::open(service).await.expect("local profile");
            let list = account
                .service
                .conversations()
                .await
                .expect("local conversations");
            (account, list)
        });
    #[cfg(feature = "groupme")]
    let connect: Option<Connect> = if cfg!(debug_assertions)
        && std::env::args().any(|s| s == "--local" || s == "--bench-ui")
    {
        None
    } else {
        Some(|| Box::pin(groupme_service::connect()))
    };
    #[cfg(not(feature = "groupme"))]
    let connect: Option<Connect> = None;
    // Builds that open signed out reopen a remembered GroupMe sign-in. Debug
    // builds open the sample chats; their Sign in reuses the remembered token.
    #[cfg(feature = "groupme")]
    let reopen: Option<Reopen> = if cfg!(debug_assertions) || connect.is_none() {
        None
    } else {
        Some(|| Box::pin(groupme_service::resume()))
    };
    #[cfg(not(feature = "groupme"))]
    let reopen: Option<Reopen> = None;
    iced::daemon(
        move || App::boot_with(account.clone(), list.clone(), connect, reopen),
        App::update,
        App::view,
    )
    .title(App::title)
    .subscription(App::subscription)
    .theme(|app: &App, _| {
        if app.dark {
            iced::Theme::Dark
        } else {
            iced::Theme::Light
        }
    })
    .default_font(ui::font(false))
    .run()
}
