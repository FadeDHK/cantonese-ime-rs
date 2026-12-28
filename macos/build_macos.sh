#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$ROOT/dist/JyutIME.app"
CONTENTS="$APP/Contents"
MACOS="$CONTENTS/MacOS"
RESOURCES="$CONTENTS/Resources"

echo "[1/4] Building Rust static library (ime-ffi)..."
(cd "$ROOT" && MACOSX_DEPLOYMENT_TARGET=13.0 cargo build --release -p ime-ffi)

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
"CFBundleDisplayName" = "JyutIME";
"org.jyutime.inputmethod.JyutIME" = "JyutIME";
"org.jyutime.inputmethod.JyutIME.Cantonese" = "JyutIME";
EOF

cat > "$RESOURCES/zh-Hant.lproj/InfoPlist.strings" <<'EOF'
"CFBundleName" = "JyutIME";
"CFBundleDisplayName" = "JyutIME";
"org.jyutime.inputmethod.JyutIME" = "JyutIME";
"org.jyutime.inputmethod.JyutIME.Cantonese" = "JyutIME";
EOF

cp "$RESOURCES/zh-Hant.lproj/InfoPlist.strings" "$RESOURCES/zh_HK.lproj/InfoPlist.strings"

# Generate native macOS template vector PDF icon (22x16 full-bleed rounded badge with transparent `JY` cutout)
# Matches Apple's native ABC input source badge proportions cleanly for dark/light/highlight states.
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

// Full-bleed rounded rectangle badge (exact same 22x16 proportions as Apple ABC / Squirrel)
let badgeRect = CGRect(x: 0.0, y: 0.0, width: pageW, height: pageH)
let badgePath = CGPath(roundedRect: badgeRect, cornerWidth: 3.4, cornerHeight: 3.4, transform: nil)
ctx.addPath(badgePath)

// Build crisp bold geometric vector glyph paths for `JY` centered inside the badge
let baseFont = NSFont.systemFont(ofSize: 10.6, weight: .bold)
let ctFont: CTFont = {
    if let desc = baseFont.fontDescriptor.withDesign(.rounded),
       let rounded = NSFont(descriptor: desc, size: 10.6) {
        return rounded as CTFont
    }
    return baseFont as CTFont
}()

let attrStr = NSAttributedString(string: "JY", attributes: [
    NSAttributedString.Key(kCTFontAttributeName as String): ctFont,
    NSAttributedString.Key(kCTKernAttributeName as String): NSNumber(value: -0.35),
])
let line = CTLineCreateWithAttributedString(attrStr)
let combined = CGMutablePath()
if let runs = CTLineGetGlyphRuns(line) as? [CTRun] {
    for run in runs {
        let count = CTRunGetGlyphCount(run)
        var glyphs = [CGGlyph](repeating: 0, count: count)
        var positions = [CGPoint](repeating: .zero, count: count)
        CTRunGetGlyphs(run, CFRangeMake(0, count), &glyphs)
        CTRunGetPositions(run, CFRangeMake(0, count), &positions)
        for i in 0..<count {
            if let gpath = CTFontCreatePathForGlyph(ctFont, glyphs[i], nil) {
                let posT = CGAffineTransform(translationX: positions[i].x, y: positions[i].y)
                combined.addPath(gpath, transform: posT)
            }
        }
    }
}
let gb = combined.boundingBoxOfPath
if !gb.isEmpty {
    var centerT = CGAffineTransform(
        translationX: badgeRect.midX - gb.midX,
        y: badgeRect.midY - gb.midY
    )
    if let centered = combined.copy(using: &centerT) {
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

# Generate macOS App Icon (`JyutIME.icns`) directly from `assets/icon.png` with crisp HIG squircle mask
ICONSET_TMP="$(mktemp -d)"
trap 'rm -rf "$ICONSET_TMP"' EXIT
if [ -s "$RESOURCES/JyutIMEMenuTemplate.tiff" ]; then
    rm -f "$RESOURCES/JyutIMETemplate.pdf"
fi
ICONSET="$ICONSET_TMP/JyutIME.iconset"
mkdir -p "$ICONSET"
swift -e '
import AppKit
import CoreGraphics

let srcURL = URL(fileURLWithPath: "'"$ROOT/assets/icon.png"'")
let outDir = "'"$ICONSET"'"
guard let srcImg = NSImage(contentsOf: srcURL) else {
    fatalError("Missing assets/icon.png")
}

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
    ctx.interpolationQuality = .high
    let pad = s * 0.08
    let rect = CGRect(x: pad, y: pad, width: s - pad * 2, height: s - pad * 2)
    let r = rect.width * 0.225
    let path = CGPath(roundedRect: rect, cornerWidth: r, cornerHeight: r, transform: nil)
    ctx.addPath(path)
    ctx.clip()
    srcImg.draw(in: rect, from: .zero, operation: .sourceOver, fraction: 1.0)
    NSGraphicsContext.restoreGraphicsState()
    if let png = rep.representation(using: .png, properties: [:]) {
        try! png.write(to: URL(fileURLWithPath: outDir + "/" + name))
    }
}
'
iconutil -c icns "$ICONSET" -o "$RESOURCES/JyutIME.icns"

echo "[3/4] Compiling Swift InputMethodKit host..."
SDK="$(xcrun --show-sdk-path)"
swiftc \
    -O \
    -whole-module-optimization \
    -sdk "$SDK" \
    -target arm64-apple-macosx13.0 \
    -import-objc-header "$ROOT/crates/ime-ffi/include/jyutime.h" \
    "$ROOT/macos/Sources/CandidateThemeTokens.swift" \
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
    -framework IOKit \
    -o "$MACOS/JyutIME"

echo "[4/4] Stripping symbols and ad-hoc code signing JyutIME.app..."
strip -x "$MACOS/JyutIME"
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"
echo "SUCCESS: Built $APP"
