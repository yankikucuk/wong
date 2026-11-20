// Turns the logo artwork into a one-bit bitmap for the vector tracer.
//
// assets/wong-logo-source.png is a dark "w" on an off-white square. Every
// pixel darker than mid-grey becomes ink. The image is enlarged four times
// first, with smooth interpolation, so the tracer sees soft edges rather
// than the source's pixel steps and draws smoother curves.
//
// Usage: swift scripts/logo/threshold-logo.swift <source.png> <output.pbm>
// Prints the background and ink colours it measured, which icon.json uses.

import AppKit

/// How many times the source is enlarged before thresholding.
let enlargement = 4
/// Luminance under which a pixel counts as ink.
let inkThreshold: CGFloat = 0.5

guard CommandLine.arguments.count == 3,
      let source = NSImage(contentsOfFile: CommandLine.arguments[1]),
      let sourceData = source.tiffRepresentation,
      let sourceBitmap = NSBitmapImageRep(data: sourceData)
else {
    FileHandle.standardError.write("usage: threshold-logo.swift <source.png> <output.pbm>\n".data(using: .utf8)!)
    exit(64)
}

let width = sourceBitmap.pixelsWide * enlargement
let height = sourceBitmap.pixelsHigh * enlargement
let enlarged = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height,
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
    colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
let context = NSGraphicsContext(bitmapImageRep: enlarged)!
context.imageInterpolation = .high
NSGraphicsContext.current = context
sourceBitmap.draw(in: NSRect(x: 0, y: 0, width: width, height: height))
NSGraphicsContext.restoreGraphicsState()

/// Whether the pixel at `x`, `y` (from the top) is ink.
func isInk(_ x: Int, _ y: Int) -> Bool {
    let colour = enlarged.colorAt(x: x, y: y)!
    let luminance = 0.2126 * colour.redComponent + 0.7152 * colour.greenComponent
        + 0.0722 * colour.blueComponent
    return luminance < inkThreshold
}

// Plain PBM: a header, then one row of 1 (ink) and 0 per line.
var rows = ["P1", "\(width) \(height)"]
rows.reserveCapacity(height + 2)
for y in 0..<height {
    rows.append(String((0..<width).map { isInk($0, y) ? "1" : "0" }))
}
try (rows.joined(separator: "\n") + "\n")
    .write(toFile: CommandLine.arguments[2], atomically: true, encoding: .ascii)

/// A colour as three sRGB components, as icon.json writes them.
func components(_ colour: NSColor) -> String {
    String(format: "%.5f,%.5f,%.5f", colour.redComponent, colour.greenComponent, colour.blueComponent)
}
let centre = sourceBitmap.pixelsWide / 2
print("background", components(sourceBitmap.colorAt(x: 40, y: 40)!))
print("ink", components(sourceBitmap.colorAt(x: centre, y: sourceBitmap.pixelsHigh * 45 / 100)!))
