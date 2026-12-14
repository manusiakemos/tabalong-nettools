#!/usr/bin/env bash
# Render the Google Play graphics from the SVG sources. Needs rsvg-convert.
# feature-graphic.svg uses Google Sans Flex: install the font first or the text falls back.
set -euo pipefail
cd "$(dirname "$0")"

# Play icon: 512x512 PNG, full-bleed (Play rounds the corners itself).
rsvg-convert -w 512 -h 512 -f png ../app-icon-mobile.svg -o play-icon-512.png

# Feature graphic: 1024x500 PNG. Play rejects alpha; rsvg-convert writes plain RGB for an opaque SVG.
rsvg-convert -w 1024 -h 500 -f png feature-graphic.svg -o feature-graphic-1024x500.png
