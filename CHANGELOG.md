# Changelog

Versions are `major.minor.patch`: patch for fixes, minor for new things, major when something works in a different way.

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
