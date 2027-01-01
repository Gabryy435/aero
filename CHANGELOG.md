# Changelog

Versions are `major.minor.patch`: patch for fixes, minor for new things, major when something works in a different way.

## 2.0.0-beta

**New**

- The G502 HERO is drawn again from scratch on the proportions of the real mouse, in the simple and in the realistic look
- The wheel of the G502 HERO turns while you scroll also when Aero shows the photo of the mouse
- What's new in the version you have is always on the Information page

**Better**

- Bringing profiles over from G HUB: DPI levels and the wired polling rate come too, a game with more than one profile keeps them all, and all connected mice are done at once. The G305 is included, but nobody has tried it yet
- Applying a saved profile brings its DPI levels with it
- Importing profiles from a file keeps their DPI levels, skips what you already have, and one bad entry no longer stops the others

**Fixed**

- On the drawing of the G502 HERO, Forward and Back were shown in the place of G7 and G8

## 1.9.0-beta

**New**

- Administrator permission given once, in Settings or in the installer: after that Windows no longer asks each time you adjust the fans or close other programs. After an update it asks once more
- Aero itself keeps running without special rights. The permission goes to a copy kept in Program Files, where only an administrator can write, which accepts a closed list of requests: fans, and closing or blocking G HUB and Armoury Crate. Turning the switch off, or uninstalling, removes it

## 1.8.0-beta

**Changed**

- Lighting effects of the Falchion Ace are now the keyboard's own, sent exactly as Armoury Crate sends them: same speeds, colors, directions and widths. Before, Aero redrew them key by key while it was open. It still does so only for more than two colors in Breathing, Reactive, Starry night, Current and Raindrops, which the keyboard cannot hold
- Chosen colors of Rainbow and Ripple are spaced as in Armoury Crate
- The Information page no longer shows the drawings of the connected devices

**New**

- Rainbow has the seven ready gradients of Armoury Crate, and Rainbow and Ripple have the width of the bands
- Lighting brought over from Armoury Crate keeps its speed, width and all nine directions

**Fixed**

- Fans on AM5 boards such as the TUF B650: curves are written the way these boards accept them, with eight points where the board has them. If one is refused the previous profile comes back, and its answers can be copied

## 1.7.1-beta

**Fixed**

- Fans on AM5 boards such as the TUF B650: Aero asked for a sensor name that these boards can leave empty for the processor fan, and then said it found no fans
- A board that does not say where to send the requests is now found in a second way, and boards that choose between PWM and DC by themselves are asked for their curve in the way they expect

**New**

- If a board still shows no fans, "Copy the details" puts its exact answers on the clipboard, to send them to whoever helps you

## 1.7.0-beta

**New**

- The touch bar of the Falchion Ace changes the volume in every profile, without Armoury Crate. A switch on the keyboard page, under Gaming, makes it answer only while you hold Fn
- What you had in Armoury Crate comes along once: the names of the six keyboard profiles, and the media functions given to the touches of the bar

**Good to know**

- Aero tells the bar what to do each time the keyboard is connected or the profile changes, and saves nothing in the keyboard. With Aero closed the bar keeps its job until the keyboard is unplugged

## 1.6.0-beta

**New**

- Fn and the arrows on the Falchion Ace: up and down change the brightness, left and right the effect, also with the window closed
- The Profile menu of the keyboard can bring back the lighting a profile had in Armoury Crate

**Fixed**

- Changing keyboard profile no longer flashes: the lighting of the old profile was written once more, and the new one was shown as a plain color first
- A lighting chosen while Aura Sync is on is kept with its profile. Before, it was lost when you came back to that profile
- The profile button and the line below the keyboard no longer blink at every change

## 1.5.0-beta

**New**

- When a new version is out, the Home page says so with an Update button. One click downloads it, installs it and restarts Aero

**Better**

- Aero looks for a new version every hour instead of once a day

**Fixed**

- Fn and A, S, D, F, G or H on the Falchion Ace now really change the profile. The keyboard leaves this to the software on the PC, and without Armoury Crate nobody did it. Aero reads Fn and those six letters from the service channel of the keyboard, and keeps nothing of what you type
- The small previews of the effects, and the keyboard page, no longer stutter on fast screens: the pace now counts the work of the graphics card too, and stays the same while the mouse moves

## 1.4.0-beta

**New**

- ASUS motherboards are on the Home page, next to the mouse and the keyboard, and no longer in Settings
- Each fan has its own curve: drag three points on the graph, or type degrees and percent, or keep one fixed speed. One click copies it to the others
- After an update Aero shows once what is new. You find it again in Settings, General, or by searching

**Better**

- Animations and dragging follow the screen, up to 180 frames per second. They used to stop at 60
- The installer shows the name of Aero instead of a drawn mouse

**Fixed**

- Changing the keyboard profile with Fn and A, S, D, F, G or H brings the lighting of that profile back at once, also with Aura Sync. Before, Aero kept painting the old one

**Good to know**

- Fan control has not been tried on a real board yet. Fans never go below 20%, the processor fan always reaches 100% by 75 °C. Aero reads back what it wrote, shows it if the board corrected it, and puts everything back if the board refuses

## 1.3.0-beta

**New**

- The mouse is drawn in its real color: Aero asks the mouse whether it is black, white, magenta or one of the other colors. If a mouse does not say, you choose it in Settings
- Realistic drawings for the G305 and the G502 HERO, next to the PRO X SUPERLIGHT 2
- Time left on battery, next to the percentage, worked out from the consumption Logitech declares for the polling rate in use (PRO X SUPERLIGHT 2)
- BHOP: a single notch of the wheel does not count unless another one follows within a time you choose, from 100 to 1000 ms. Shown only if the mouse firmware has it
- The wheel of the drawn mouse turns with the real one, up when you scroll up and down when you scroll down
- Keep G HUB or Armoury Crate closed for good, also after a restart. Windows asks for your permission once. Turn the switch off and everything is back as it was. The ASUS lighting service is left alone, Aura Sync needs it
- A page for ASUS motherboards: model and BIOS, a link to the support page, the Windows power plan, and the speed of each fan

**Fixed**

- The Enter key has the same raised look as all the others
- Changing style quickly no longer leaves the previous ones showing through: only the last one is visible
- Blur and opacity of Liquid Glass now make a clear difference along their whole range

**Good to know**

- Fan control is new and has not been tried on a real board yet: it uses the door ASUS itself puts in Windows. Aero never goes below 20% for the processor and 60% for the case, always reaches 100% at 75 °C, reads back what it wrote, and puts everything back if the board refuses
- Fan rpm and temperatures are not shown: these boards give them only to a system driver, and Aero installs none

## 1.2.0-beta

**New**

- First steps: whoever opens Aero for the first time finds a short row on the Home page. Each step takes you where it is done and gets its tick only when it is really done. Search for "help" to see it again

**Better**

- Moving over a button or dragging a selector redraws only the part of the window that changes, not all of it. On a large 180 Hz screen dragging takes a fraction of the processor and graphics card it did
- Search opened with Ctrl + K is there at once, and Esc closes it at once. With the mouse it still comes out of its button like a drop

**Fixed**

- The "Assignments on" switch no longer looks on when macros could not start or the mouse is using its onboard memory

## 1.1.3-beta

**Fixed**

- The moving background was very heavy on the processor: it was drawn from scratch, twice, for every frame. It now looks the same, still at 60 frames per second, for a small part of the work
- With Liquid Glass off, a page that is standing still is no longer redrawn just because the background behind it moves
- Dragging and scrolling with a gaming mouse no longer slow the window down: Aero draws once per screen refresh instead of once per mouse message
- With macros on, listening to the mouse costs almost nothing, also while you play: movements are collected in batches on their own thread and never wake the window
- Style previews in Settings cost much less while they move

## 1.1.2-beta

**Fixed**

- "Record again" no longer loses the macro: if you press nothing the old one comes back, and a new recording can be undone
- When you assign your first macro, Aero says that macros stop if you close it, and offers to keep running
- If macros could not start you now read why, with a button to try again, instead of "Ready"
- When the mouse is using its onboard memory, a button next to the message hands control back to Aero
- A sleeping mouse and an unplugged one are now told apart everywhere
- Tabs and selectors stay glued to your hand while you drag, never step back when you let go, and accept a slightly diagonal flick
- After a pause, animations start from where they were instead of jumping ahead
- Menus, search and layout can be opened with Narrator and other screen readers
- Macros that press Alt + Tab, Alt + F4 or the Windows key work even while those keys are blocked for you
- "Try again" on the keyboard page sends the choice that failed, instead of only reading the keyboard
- With G HUB open, the Sensitivity page says that the change is waiting for it to close
- Saved values are marked as in use only after the mouse confirms them
- Search works without accents, and the style name you see comes first
- Key names follow your language: Del, Entf, Suppr, Canc
- In a small window the device names on the Home page line up again
- Long macros no longer run past the edge of their panel

## 1.1.1-beta

**Fixed**

- Every animation now runs at an even 60 frames per second or more, in step with your screen. Before, frames came out unevenly when vertical sync is turned off in the graphics card settings, as many players do
- The mouse no longer stutters when its page opens for the first time: Aero was restarting the macros in that very moment
- Menus, search and the layout panel open without dropped frames: the glass drop costs less than half to draw
- Moving backgrounds go from 15 or 30 to 60 frames per second
- Aero reads the real refresh rate of the screen as soon as it opens, and again when you move it to another one

## 1.1.0-beta

First public version.

**New**

- Button groups can switch on by themselves with a game or a program. They can also be renamed and deleted
- Search (Ctrl + K) finds every page, effect and setting, also by everyday words like "rgb" or "startup"
- Changes waiting to be written to the mouse can be discarded
- The keyboard page shows its six profiles with the light each one holds
- Ready-made macros are offered inside every new macro, not only the first time
- An installer, next to the version that needs no installation

**Better**

- Every keyboard effect is painted by Aero on one clock, so the preview and the keys move together
- With the Ripple effect, pressing a key again starts a second wave and the first one still reaches the end
- Menus detach from their button like a real drop
- Aero uses far less CPU and GPU while something moves
- Plainer words, clearer switches, and headings for screen readers

**Fixed**

- The keyboard no longer stays frozen if Aero is closed abruptly: the light comes back at the next start
- An empty macro nobody filled no longer stays in the list
- The lighting page no longer shows an empty row where "Color" should be
