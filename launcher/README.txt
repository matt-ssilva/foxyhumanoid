foxyhumanoid (experimental)
===========================

A compatibility layer that runs one Xbox Series title on Windows: foxycat
(CPU work up to perf16) and foxydillo (the Ideia D, d1) in one program, forked
from foxhound. No game files are included, and none will be: bring your own
copy. See DISCLAIMER.md.

Which build this is
-------------------
The launcher's window shows it under the name: build, commit, date, the first
8 hex digits of the layer's SHA-256, and one line on what the build carries.
They come from foxyhumanoid-layer.txt beside foxyhumanoid-layer.exe (the
SHA-256 is worked out from the exe itself). The same goes into the first line
of every log, and the game's window title and on-screen clock carry the build
name ("FOXYHUMANOID h1 hh:mm:ss F n").

What you need
-------------
- Your own copy of the title (its folder with the .exe).
- Windows 10 or 11, 64-bit, with the Agility SDK in the D3D12 folder beside
  the layer (Shader Model 6.6). A DirectX 12 graphics card, current drivers.
- 32 GB of RAM (keep the page file on), an SSD for the title's files.
- 8 GB of video memory or more: choose the Series S profile ("1080p class").
- Only for DLSS: NVIDIA's Streamline SDK, downloaded by you from NVIDIA
  (its licence does not let it be shipped here).

Tested on one PC only: RTX 3060 Ti 8 GB, Ryzen 5 3600X, 32 GB RAM, Windows 10
19045, 1080p, Series S profile, DLSS off. It runs at about 10 fps there today
(the goal of the project is 30).

Start
-----
1. Keep Foxyhumanoid.exe, foxyhumanoid-layer.exe (with its .txt) and the
   D3D12 folder together.
2. Start Foxyhumanoid.exe. Windows may warn about an unknown publisher (the
   programs are not signed): "More info" > "Run anyway".
3. First start: choose the folder that holds your copy of the title. This is
   asked once. A shortcut "Foxyhumanoid" is put on the desktop.
4. Press Play.
   - First time, and after a build that changes the shader translator: the
     title's shaders are translated (2 to 3 minutes) and the pipelines of
     earlier runs are compiled (up to an hour on a 6-core processor). Do not
     press Skip: without them the game runs at about 3 fps.
   - Builds that change only the host side start at once.
5. While playing, F1 opens the settings.

Controls
--------
A gamepad works. For keyboard and mouse, "Controls" in the launcher or the F1
menu gives every pad function two keys or mouse buttons. Defaults: WASD move,
mouse or IJKL look, Enter or Space = A, Backspace = B, X = X, Y = Y,
Esc = Menu, Tab = View, Q/E = bumpers, right/left mouse button or Z/C =
left/right trigger, F or Shift = left stick press, H or middle button = right
stick press, arrow keys = d-pad.

Further switches
----------------
"Further switches" in the launcher takes one NAME=value a line. Edit them, or
launcher.ini, only with the launcher closed: it writes launcher.ini again when
Play is pressed and when it closes. The line "switches:" at the top of each
log shows what a run really used.

Where things are
----------------
Settings   %LOCALAPPDATA%\foxyhumanoid\launcher.ini
Logs       the logs folder beside Foxyhumanoid.exe (times inside are UTC)
Caches     %LOCALAPPDATA%\foxyhumanoid\cache   (shaders and pipelines)
Saves      %LOCALAPPDATA%\foxyhumanoid\data
Controls   %LOCALAPPDATA%\foxyhumanoid\controls.txt

Nothing here is shared with an install of foxhound, foxycat or foxydillo.
