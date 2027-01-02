// Starling turns on LAN authentication for any signed-in account, then asks Mojang to verify each
// guest. Under an Ely.by host that refuses Ely.by and offline guests, so its world runs offline.
fn ely_offline_lan(launch: Launch) -> Launch {
    let mut launch = launch;
    if mod_e4mc_starling::ely_host() {
        launch.online_auth = false;
    }
    launch
}
