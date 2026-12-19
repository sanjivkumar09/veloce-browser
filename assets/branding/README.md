# Veloce browser branding

The primary mark combines champagne and ivory on a graphite tile. The rendered app icon preserves the original asymmetry and adds a satin finish. The vector equivalents use gradients to approximate the light on the high-resolution icon.

## Windows
Use veloce.ico for the application, installer, taskbar and shortcuts. It contains 10 images at 16, 20, 24, 32, 40, 48, 64, 96, 128 and 256 pixels. The smallest four have a wider gap and simplified highlights for clarity. The windows folder includes standalone PNG files at these sizes, plus 512 and 1024 pixels. Use the size closest to the physical pixels needed at the current DPI.

## Browser surfaces
- veloce-app-icon.png is the large, full-color icon with transparent corners.
- veloce-symbol.png and veloce-wordmark-dark.png are for dark surfaces.
- veloce-symbol-light.png and veloce-wordmark-light.png are for light surfaces.
- The vector folder contains matching SVG artwork with outlined lettering. No font installation is needed.
- Veloce-Preview.png shows the two wordmarks and the compact Windows icons on light and dark backgrounds.

## Integration
Keep the existing application ID and profile storage paths. The original package filenames remain available for drop-in replacement. Embed the ICO in your Windows resources and use the same icon resource for the main window. Check the installed browser at 100%, 125% and 150% display scaling. PNG assets should be cached at the intended display size. Preserve the transparent background and aspect ratio.
