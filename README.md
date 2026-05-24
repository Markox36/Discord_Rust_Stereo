# Discord Rust Stereo

Patcher de audio stereo para Discord en Linux (y Windows/macOS). Reemplaza el módulo nativo `discord_voice.node` con una versión parcheada que habilita Opus en modo stereo (`kAudio`) en lugar de mono (`kVoip`).

## Compilar

Requiere Rust (stable):

```bash
cargo build --release
```

El binario queda en `target/release/discord-stereo-hub`.

## Uso

1. Ejecuta el binario.
2. Apunta a tu carpeta de instalación de Discord (o deja que lo detecte automáticamente).
3. Pulsa **Patch** — descarga el módulo parcheado y reinicia Discord.
4. Pulsa **Revert** para restaurar el módulo original.

## Notas

- Los archivos parcheados para Linux están en `payload/linux/` (vía Git LFS).
- El parche actúa en la capa WebRTC/Opus. Para forzar stereo en la captura del micrófono, usa además un plugin de Vencord.
- El backup original se guarda en `~/.local/share/DiscordStereoHubSimple/backups/`.
