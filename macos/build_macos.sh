#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$ROOT/dist/JyutIME.app"
CONTENTS="$APP/Contents"
MACOS="$CONTENTS/MacOS"
RESOURCES="$CONTENTS/Resources"

echo "[1/4] Building Rust static library (ime-ffi)..."
(cd "$ROOT" && cargo build --release -p ime-ffi)

if [ ! -f "$ROOT/data/jyutime.dat" ]; then
    echo "ERROR: $ROOT/data/jyutime.dat not found. Run ime-compiler first."
    exit 1
fi

echo "[2/4] Assembling JyutIME.app bundle..."
rm -rf "$APP"
mkdir -p "$MACOS" "$RESOURCES"
cp "$ROOT/macos/Info.plist" "$CONTENTS/Info.plist"
cp "$ROOT/data/jyutime.dat" "$RESOURCES/jyutime.dat"

# Generate localized InfoPlist.strings so macOS shows clean display names instead of raw IDs
for lproj in en.lproj zh-Hant.lproj zh_HK.lproj; do
    mkdir -p "$RESOURCES/$lproj"
done

cat > "$RESOURCES/en.lproj/InfoPlist.strings" <<'EOF'
"CFBundleName" = "JyutIME";
"CFBundleDisplayName" = "JyutIME Cantonese";
"org.jyutime.inputmethod.JyutIME" = "JyutIME";
"org.jyutime.inputmethod.JyutIME.Cantonese" = "JyutIME - Cantonese";
EOF

cat > "$RESOURCES/zh-Hant.lproj/InfoPlist.strings" <<'EOF'
"CFBundleName" = "JyutIME 粵拼";
"CFBundleDisplayName" = "JyutIME 粵拼";
"org.jyutime.inputmethod.JyutIME" = "JyutIME 粵拼";
"org.jyutime.inputmethod.JyutIME.Cantonese" = "JyutIME 粵拼";
EOF

cp "$RESOURCES/zh-Hant.lproj/InfoPlist.strings" "$RESOURCES/zh_HK.lproj/InfoPlist.strings"

# Generate native macOS template vector PDF icon (22x16 full-bleed rounded badge with transparent `粵` cutout)
# Naming it `*Template.pdf` forces macOS AppKit / TextInputMenuAgent to always invert cleanly for dark/light/highlight.
swift -e '
import AppKit
import CoreGraphics
import CoreText

let pageW: CGFloat = 22
let pageH: CGFloat = 16
var mediaBox = CGRect(x: 0, y: 0, width: pageW, height: pageH)

let outURL = URL(fileURLWithPath: "'"$RESOURCES/JyutIMETemplate.pdf"'")
guard let ctx = CGContext(outURL as CFURL, mediaBox: &mediaBox, nil) else {
    fatalError("Failed to create PDF context")
}

ctx.beginPDFPage(nil)

// Full-bleed rounded rectangle badge (exact same 22x16 proportions as Squirrel rime.pdf)
let badgeRect = CGRect(x: 0.0, y: 0.0, width: pageW, height: pageH)
let badgePath = CGPath(roundedRect: badgeRect, cornerWidth: 3.2, cornerHeight: 3.2, transform: nil)
ctx.addPath(badgePath)

// Build vector glyph path for `粵` centered inside the badge
let ctFont = CTFontCreateWithName("PingFangHK-Semibold" as CFString, 12.2, nil)
var chars: [UniChar] = Array("粵".utf16)
var glyph: CGGlyph = 0
if CTFontGetGlyphsForCharacters(ctFont, &chars, &glyph, 1),
   let glyphPath = CTFontCreatePathForGlyph(ctFont, glyph, nil) {
    let gb = glyphPath.boundingBoxOfPath
    let tx = badgeRect.midX - gb.midX
    let ty = badgeRect.midY - gb.midY
    var t = CGAffineTransform(translationX: tx, y: ty)
    if let centered = glyphPath.copy(using: &t) {
        ctx.addPath(centered)
    }
}

ctx.setFillColor(red: 0.0, green: 0.0, blue: 0.0, alpha: 1.0)
ctx.fillPath(using: .evenOdd)

ctx.endPDFPage()
ctx.closePDF()

// Also render a crisp multi-resolution Template TIFF (1x 22x16 + 2x 44x32) for Ctrl+Space switcher & menu bar
if let pdfImg = NSImage(contentsOf: outURL) {
    func renderRep(_ pw: Int, _ ph: Int) -> NSBitmapImageRep {
        let rep = NSBitmapImageRep(
            bitmapDataPlanes: nil,
            pixelsWide: pw,
            pixelsHigh: ph,
            bitsPerSample: 8,
            samplesPerPixel: 4,
            hasAlpha: true,
            isPlanar: false,
            colorSpaceName: .calibratedRGB,
            bytesPerRow: 0,
            bitsPerPixel: 0
        )!
        rep.size = NSSize(width: pageW, height: pageH)
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
        pdfImg.draw(in: NSRect(x: 0, y: 0, width: pageW, height: pageH))
        NSGraphicsContext.restoreGraphicsState()
        return rep
    }
    let tiffURL = URL(fileURLWithPath: "'"$RESOURCES/JyutIMEMenuTemplate.tiff"'")
    let reps = [renderRep(22, 16), renderRep(44, 32)]
    if let data = NSBitmapImageRep.tiffRepresentationOfImageReps(in: reps, using: .lzw, factor: 1.0) {
        try! data.write(to: tiffURL)
    }
}
'

# Generate clean Finder / System Settings app icon (`JyutIME.icns`)
ICONSET="$(mktemp -d)/JyutIME.iconset"
mkdir -p "$ICONSET"
swift -e '
import AppKit
import CoreGraphics
import CoreText

let outDir = "'"$ICONSET"'"
let sizes: [(Int, String)] = [
    (16, "icon_16x16.png"), (32, "icon_16x16@2x.png"),
    (32, "icon_32x32.png"), (64, "icon_32x32@2x.png"),
    (128, "icon_128x128.png"), (256, "icon_128x128@2x.png"),
    (256, "icon_256x256.png"), (512, "icon_256x256@2x.png"),
    (512, "icon_512x512.png"), (1024, "icon_512x512@2x.png"),
]
for (px, name) in sizes {
    let s = CGFloat(px)
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
    )!
    NSGraphicsContext.saveGraphicsState()
    let gctx = NSGraphicsContext(bitmapImageRep: rep)!
    NSGraphicsContext.current = gctx
    let ctx = gctx.cgContext
    let pad = s * 0.08
    let rect = CGRect(x: pad, y: pad, width: s - pad * 2, height: s - pad * 2)
    let r = s * 0.22
    let path = CGPath(roundedRect: rect, cornerWidth: r, cornerHeight: r, transform: nil)
    ctx.addPath(path)
    ctx.clip()
    let grad = CGGradient(
        colorsSpace: CGColorSpaceCreateDeviceRGB(),
        colors: [
            CGColor(red: 0.08, green: 0.45, blue: 0.96, alpha: 1.0),
            CGColor(red: 0.04, green: 0.27, blue: 0.72, alpha: 1.0),
        ] as CFArray,
        locations: [0.0, 1.0]
    )!
    ctx.drawLinearGradient(grad, start: CGPoint(x: 0, y: s), end: CGPoint(x: 0, y: 0), options: [])
    let ctFont = CTFontCreateWithName("PingFangHK-Semibold" as CFString, s * 0.56, nil)
    var chars: [UniChar] = Array("粵".utf16)
    var glyph: CGGlyph = 0
    if CTFontGetGlyphsForCharacters(ctFont, &chars, &glyph, 1),
       let gpath = CTFontCreatePathForGlyph(ctFont, glyph, nil) {
        let gb = gpath.boundingBoxOfPath
        var t = CGAffineTransform(translationX: rect.midX - gb.midX, y: rect.midY - gb.midY)
        if let centered = gpath.copy(using: &t) {
            ctx.addPath(centered)
            ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
            ctx.fillPath()
        }
    }
    NSGraphicsContext.restoreGraphicsState()
    if let png = rep.representation(using: .png, properties: [:]) {
        try! png.write(to: URL(fileURLWithPath: outDir + "/" + name))
    }
}
'
iconutil -c icns "$ICONSET" -o "$RESOURCES/JyutIME.icns"
rm -rf "$(dirname "$ICONSET")"

echo "[3/4] Compiling Swift InputMethodKit host..."
SDK="$(xcrun --show-sdk-path)"
swiftc \
    -O \
    -sdk "$SDK" \
    -target arm64-apple-macosx13.0 \
    -import-objc-header "$ROOT/crates/ime-ffi/include/jyutime.h" \
    "$ROOT/macos/Sources/RustBridge.swift" \
    "$ROOT/macos/Sources/CandidateWindow.swift" \
    "$ROOT/macos/Sources/SettingsWindow.swift" \
    "$ROOT/macos/Sources/JyutIMKController.swift" \
    "$ROOT/macos/Sources/main.swift" \
    "$ROOT/target/release/libjyutime_ffi.a" \
    -framework AppKit \
    -framework SwiftUI \
    -framework InputMethodKit \
    -framework Carbon \
    -o "$MACOS/JyutIME"

echo "[4/4] Ad-hoc code signing JyutIME.app..."
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"
echo "SUCCESS: Built $APP"
