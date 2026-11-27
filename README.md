# NextStation Launcher

A portable Windows launcher for Minecraft: Java Edition. Single EXE, no installer,
no data written outside its own folder.

## Status

In development. Modpack installation (CurseForge / Modrinth) is implemented;
Microsoft sign-in and game launch are being integrated.

## What it does

- Installs modpacks: resolves the manifest, downloads mods, the vanilla base,
  libraries and assets, installs NeoForge/Forge/Fabric/Quilt, verifies files,
  and registers the instance.
- Keeps every instance self-contained under `versions/<pack-version>/`.
- Uses the user's own Microsoft account. Sign-in uses the OAuth 2.0 device code
  flow with the `XboxLive.signin` and `offline_access` scopes.

## Account & data handling

- Passwords are never requested, collected, or stored.
- Refresh tokens are stored locally on the user's machine, encrypted with
  Windows DPAPI.
- The launcher does not proxy, relay, or inspect game traffic.
- No analytics, advertising, or account sharing.

## Distribution

Distributed as a single portable executable. No client secret is used;
this is a public client application.

## Planned integrations

- Server management for Minecraft: Java Edition.
- EasyTier-based peer-to-peer multiplayer: the official CLI is downloaded at
  runtime and runs as a separate process.
- SakuraFrp tunneling through its public API, with a launcher-owned UI.

## License

GNU General Public License v3.0 only (GPL-3.0-only). See [LICENSE](LICENSE).

Third-party components and references are listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Disclaimer

Not affiliated with Mojang Studios or Microsoft.

## Contact

GitHub: [@Tonywqs](https://github.com/Tonywqs)
