# E4mc-starling

Open your world to LAN in Starling, and friends can join from anywhere. No port forwarding, no server to rent.

This is an unofficial [Starling](https://github.com/starling-client/starling) port of [e4mc](https://modrinth.com/project/qANg5Jrr) by Skye. Only the host needs the mod.

![E4mc-starling banner](E4mc-starling-banner.png)

## Install

1. Download `E4mc-starling.smod` from the Releases page.
2. In Starling, open **Mods**, import the file and turn it on.
3. Press **Compile**, then restart the game.

If you have an older e4mc mod installed, remove it first.

## Use

1. Open your world to LAN.
2. Wait for the address in chat, and tap it to copy it.
3. Send it to your friends. They join it like any server.

Sharing stops when you close LAN or leave the world.

## Commands

Only the world's owner can use these.

| Command | What it does |
|---|---|
| `/e4mc start` | Share the open world |
| `/e4mc stop` | Stop sharing it |
| `/e4mc restart` | Reconnect after a drop |
| `/e4mc doctor` | Find out what went wrong |
| `/e4mc whitelist on` / `off` | Let only listed names in, or everyone |
| `/e4mc whitelist add <name>` / `remove <name>` | Change the list |
| `/e4mc whitelist list` | Show the list |
| `/e4mc ban <name>` / `pardon <name>` | Kick a player and keep them out, or undo it |
| `/e4mc banlist` | Show who is banned |

## Settings

The file is `config/e4mc_starling/e4mc.toml`.

| Setting | Default | What it does |
|---|---|---|
| `hostEnabled` | `true` | Share the world every time you open to LAN. Set it to `false` to start it yourself with `/e4mc start` |
| `hideDomainInChat` | `false` | Hide the address in chat, for streaming or recording |
| `useWhiteList` | `false` | Let only listed names in |
| `restoreDedicatedCommands` | `true` | Turn on the ban and whitelist commands |
| `useBroker` | `true` | Pick a relay near you. Set it to `false` to use `relayHost` and `relayPort` |

## Good to know

- Anyone who has the address can try to join. Share it only with people you trust, or turn on the whitelist.
- The whitelist and bans go by name only.
- If you host with an Ely.by account, the world runs in offline mode, so Ely.by and offline players can join. Names are not verified: anyone with the address can join under any name, including a whitelisted one.
- Your world's traffic goes through an e4mc relay.
- Dialtone, the direct connection option in the original, is not supported.

## Version

0.1.1, made for Starling 0.9.3.

## Credits and license

MIT, the same as the original. e4mc and its icon are by Skye. Starling port by notKRISHNA007. Not affiliated with the original author. See `NOTICE` for the license text.
