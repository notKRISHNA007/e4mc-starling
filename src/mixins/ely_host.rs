// Only the window's side knows which kind of account is signed in.
fn ely_host() {
    mod_e4mc_starling::set_ely_host(sunrise_client::auth::current().is_some_and(|a| a.is_ely()));
}
