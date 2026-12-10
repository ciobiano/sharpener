Sharpener for Linux

Move this folder somewhere it can stay, such as ~/.local/opt, then run

    ./sharpener

To add Sharpener to your app launcher with its icon, run this once from the folder:

    scripts/install-linux-desktop.sh

The launcher entry points at this folder, so run the script again if you move it.

Sharpener needs Vulkan or OpenGL, which desktop distributions include. On a minimal Debian or
Ubuntu install, add the libraries with

    sudo apt install libxkbcommon-x11-0 libxcb-xkb1 libvulkan1 mesa-vulkan-drivers

It runs on X11 and Wayland. Projects are saved in ~/Documents/Sharpener.

sharpener-mcp, next to the app, is the bridge that AI agents use to work on your canvas.

What differs from the Mac version:
- There are no automatic updates. Download new versions from
  https://github.com/ciobiano/sharpener/releases
- Video export needs macOS, so the Video section is disabled.

Sharpener is free and open source: https://github.com/ciobiano/sharpener
The licenses are in LICENSE-MIT, LICENSE-APACHE and THIRD_PARTY.md.
