<h1 align="center">aero.</h1>

<p align="center">One light window for your Logitech mouse and your ROG Falchion Ace, instead of G HUB and Armoury Crate.</p>

<p align="center">
  <a href="https://github.com/Gabryy435/aero/releases/latest/download/Aero-Setup.exe"><img alt="Download setup" src="https://img.shields.io/badge/DOWNLOAD-SETUP-2ea44f?style=for-the-badge"></a>
  <a href="https://github.com/Gabryy435/aero/releases/latest"><img alt="Latest version" src="https://img.shields.io/github/v/release/Gabryy435/aero?label=VERSION&style=for-the-badge&color=555"></a>
</p>

![Aero home, with a mouse and a keyboard](docs/home.png)

## What it does

**Mouse**

- Five speed levels, polling rate up to what the mouse supports, lift-off distance
- What each button does: clicks, shortcuts, media keys, macros
- Button groups that switch on by themselves when a game comes to the front
- Macros recorded by pressing the keys, with real or even timing
- The profiles stored inside the mouse: read, edit, and write after you confirm. Aero saves a copy on the PC first
- The mouse in its real color, with the battery time left and a wheel that turns with yours
- BHOP, from 100 to 1000 ms, if the firmware of the mouse has it

**Keyboard**

- Ten lighting effects, up to six colors, any speed, and a preview that moves in step with the real keys
- The six profiles inside the keyboard, one click away
- Locks for the Windows key, Alt + Tab, Alt + F4 and Shift + Tab while you play
- Aura Sync for the other ASUS lights, if Armoury Crate is installed

**ASUS motherboard**

- Model, BIOS and support page, the Windows power plan, and a curve for each fan, three points to drag or type, within limits that stay safe. Fans need administrator permission, and this part is new: it has not been tried on a real board yet

**Aero itself**

- Ten styles, each one dark and light, plus your own with your colors or a picture
- Ctrl + K finds every page and setting
- English, Italian, French, German and Romanian
- Keyboard navigation, screen readers, high contrast and the Windows text size

| | |
|---|---|
| ![Lighting](docs/lighting.png) | ![Speed](docs/speed.png) |
| ![Styles](docs/styles.png) | ![Your own style](docs/your-style.png) |

## Download

| File | For whom |
|---|---|
| [**Aero-Setup.exe**](https://github.com/Gabryy435/aero/releases/latest/download/Aero-Setup.exe) | Installs Aero for your user, adds it to the Start menu, and removes it from Windows "Installed apps". No administrator needed |
| [**Aero-Portable.zip**](https://github.com/Gabryy435/aero/releases/latest/download/Aero-Portable.zip) | Unzip it anywhere and open `AeroHub.exe`. Nothing is installed |

The files are not signed, so Windows may say "Windows protected your PC". Choose **More info**, then **Run anyway**. Each release lists the SHA-256 of its files.

Aero looks for a new version every hour, tells you on the Home page, and installs it when you close it or press Update. It only takes files from this page whose SHA-256 matches. You can turn this off in Settings, General.

On first start you can bring along what you already had: speeds and polling rate from G HUB, lighting from Armoury Crate.

## Supported devices

- Logitech PRO X SUPERLIGHT 2, G502 HERO, G305
- ASUS ROG Falchion Ace
- ASUS motherboards, starting with PRIME Z370-P and TUF B650

Windows 10 and 11, 64 bit. This is a beta, tested mostly on Windows 11 with a PRO X SUPERLIGHT 2 and a Falchion Ace. The G502 HERO, the G305 and Windows 10 have had less testing.

## Good to know

- Close G HUB while you use Aero: both write to the same mouse. Aero tells you when it is open, and can close it for you. Settings, General can also keep G HUB and Armoury Crate closed after a restart, and put everything back.
- Macros and button actions need Aero running, also from the tray.
- With Aero closed, the keyboard goes back to its own version of the effect.
- For the effects that react to typing, and for macros, Aero asks Windows which keys and buttons are down. Key presses for the effects stay in memory for a few seconds and are never saved or sent. For the Fn shortcuts (a letter for the profile, the arrows for brightness and effect) Aero listens to the channel where the Falchion Ace reports its keys: it looks only at Fn and those ten keys, and keeps nothing.
- Remapping keyboard keys, the touch bar and firmware updates still need Armoury Crate.
- The only thing Aero uses the Internet for is checking this page for updates. No account, no telemetry.

## Pictures of mice and keyboards

Aero ships no manufacturer photo. With the realistic look it uses the pictures it finds on your PC, from G HUB and Armoury Crate or in the `foto` folder of its data (`superlight2.png`, `g502.png`, `g305.png`, and `superlight2-white.png` for a white one), and draws its own where there is none.

## Build

You need [Rust](https://rustup.rs) with the MSVC toolchain, the C++ tools for x64 and x86, and the Windows SDK.

```powershell
rustup target add i686-pc-windows-msvc
powershell -ExecutionPolicy Bypass -File .\build.ps1
```

The three programs end up in `dist`. See [CONTRIBUTING](CONTRIBUTING.md) for the tests and a map of the code. Most of the code and its comments are in Italian.

## License

[MIT](LICENSE). The libraries it uses are listed in [THIRD-PARTY](THIRD-PARTY.md).

Aero is not affiliated with Logitech or ASUS. Their names belong to their owners.
