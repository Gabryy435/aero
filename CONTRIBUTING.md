# Contributing

Issues are welcome, in English or Italian. For a device problem, say which mouse or keyboard, whether it is on the cable or the receiver, and whether G HUB or Armoury Crate is open.

## Tests

```powershell
cd source\aero
cargo test --bin AeroHub
cargo clippy --all-targets -- -D warnings
```

They draw every screen without opening a window, in five languages and several sizes, and look for cut text, overlaps and low contrast. They never write to a device. Tests marked `ignored` with `WRITES to the connected` do: read them before running them.

To try Aero without touching your settings or your mouse:

```powershell
AeroHub.exe --qa-data C:\some\empty\folder --qa-sola-lettura
```

## Where things are

| | |
|---|---|
| `src/mouse.rs`, `hid.rs`, `motore.rs`, `memoria.rs` | Logitech HID++ and the memory inside the mouse |
| `src/falchion.rs`, `keyboard.rs`, `luci.rs`, `effetti_tastiera.rs` | The Falchion Ace and its effects |
| `src/aura*.rs` | Aura Sync, through the separate 32-bit `AeroAura.exe` |
| `src/macros.rs`, `ingresso.rs`, `blocchi.rs` | Macros, button groups, key locks |
| `src/gfx.rs`, `liquido.rs`, `ui.rs`, `componenti.rs`, `tema.rs` | Direct2D drawing, glass, controls, styles |
| `src/*_vista.rs`, `home.rs`, `impostazioni.rs`, `pannello.rs`, `comandi.rs` | The pages and the search |
| `src/scatti.rs` | Pictures of every screen, and the tests that check them |
| `src/installa` | The installer |
| `lingue` | The texts, one file per language. Every key must exist in all five |
