fn publish(game: &crate::game::ServerGame<'_>) {
    // Without the hub the change stays pending and this runs again later.
    let (::core::option::Option::Some(_), ::core::option::Option::Some(serving)) = (game.server.lan.as_ref(), game.server.serving.as_ref()) else {
        return;
    };
    match serving.pending.as_ref() {
        ::core::option::Option::Some(Publish::Open(_, settings)) => mod_e4mc_starling::on_published(settings.port),
        ::core::option::Option::Some(Publish::Close) => mod_e4mc_starling::on_closed(),
        ::core::option::Option::None => {}
    }
}
