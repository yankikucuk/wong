// Draws the traced "w" (a PDF from the tracer) onto a transparent square
// PNG, keeping the glyph where it sits in the logo. Icon Composer places
// layer images on its 1024-point canvas, so the same position carries over
// to the icon.
//
// Usage: swift scripts/logo/render-glyph.swift <glyph.pdf> <output.png> <size>

import AppKit

guard CommandLine.arguments.count == 4,
      let glyph = NSImage(contentsOfFile: CommandLine.arguments[1]),
      let size = Int(CommandLine.arguments[3]), size > 0
else {
    FileHandle.standardError.write("usage: render-glyph.swift <glyph.pdf> <output.png> <size>\n".data(using: .utf8)!)
    exit(64)
}

let bitmap = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
    colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
NSGraphicsContext.current!.imageInterpolation = .high
glyph.draw(in: NSRect(x: 0, y: 0, width: size, height: size))
NSGraphicsContext.restoreGraphicsState()

guard let png = bitmap.representation(using: .png, properties: [:]) else {
    FileHandle.standardError.write("render-glyph: could not encode the PNG\n".data(using: .utf8)!)
    exit(1)
}
try png.write(to: URL(fileURLWithPath: CommandLine.arguments[2]))
