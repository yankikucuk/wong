// Builds the macOS app icon from the logo artwork.
//
// The source artwork (assets/wong-logo-source.png) is a rounded square on a
// black, non-transparent background that fills almost the whole canvas.
// macOS icons need transparent corners and the body inset on Apple's icon
// grid (an 824 pt body on a 1024 pt canvas), otherwise wong looks larger
// than every other icon in the Dock. This script:
//   1. finds the artwork's body by scanning for non-black pixels,
//   2. scales it to the 824 pt body size, centred on a 1024 canvas,
//   3. clips the corners just inside the artwork's own rounding so the black
//      corners disappear.
//
// Usage: swift scripts/make-app-icon.swift <source.png> <output.png>

import AppKit
import CoreGraphics

let canvasSize = 1024
let bodySize: CGFloat = 824
/// Apple's grid uses a 185 pt continuous-corner squircle, which bulges less
/// at the corners than a circular arc. The artwork's own rounding starts
/// about 65 pt in along the diagonal, so a circular radius of 235 pt clips
/// just inside it and leaves no black slivers.
let bodyCornerRadius: CGFloat = 235
/// Pixels trimmed from each side of the detected body: the artwork's outer
/// rim fades into black and would show as a dark outline.
let rimTrim: CGFloat = 10
/// Channel value under which a pixel counts as background black.
let backgroundThreshold: UInt8 = 24

guard CommandLine.arguments.count == 3 else {
    FileHandle.standardError.write("usage: make-app-icon.swift <source.png> <output.png>\n".data(using: .utf8)!)
    exit(64)
}
let sourceURL = URL(fileURLWithPath: CommandLine.arguments[1])
let outputURL = URL(fileURLWithPath: CommandLine.arguments[2])

guard let source = NSImage(contentsOf: sourceURL)?.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
    fatalError("cannot read \(sourceURL.path)")
}

/// Bounding box of every pixel brighter than the background, in image
/// coordinates (origin top left).
func bodyBounds(of image: CGImage) -> CGRect {
    let width = image.width, height = image.height
    var pixels = [UInt8](repeating: 0, count: width * height * 4)
    let context = CGContext(
        data: &pixels, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
        space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
    var minX = width, minY = height, maxX = 0, maxY = 0
    for y in 0..<height {
        for x in 0..<width {
            let offset = (y * width + x) * 4
            if max(pixels[offset], pixels[offset + 1], pixels[offset + 2]) > backgroundThreshold {
                minX = min(minX, x); maxX = max(maxX, x)
                minY = min(minY, y); maxY = max(maxY, y)
            }
        }
    }
    return CGRect(x: minX, y: minY, width: maxX - minX + 1, height: maxY - minY + 1)
}

let bounds = bodyBounds(of: source).insetBy(dx: rimTrim, dy: rimTrim)
guard let body = source.cropping(to: bounds) else { fatalError("empty artwork") }

let output = CGContext(
    data: nil, width: canvasSize, height: canvasSize, bitsPerComponent: 8, bytesPerRow: 0,
    space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
let inset = (CGFloat(canvasSize) - bodySize) / 2
let bodyRect = CGRect(x: inset, y: inset, width: bodySize, height: bodySize)
output.addPath(CGPath(roundedRect: bodyRect, cornerWidth: bodyCornerRadius, cornerHeight: bodyCornerRadius, transform: nil))
output.clip()
output.interpolationQuality = .high
output.draw(body, in: bodyRect)

let icon = NSBitmapImageRep(cgImage: output.makeImage()!)
try icon.representation(using: .png, properties: [:])!.write(to: outputURL)
print("wrote \(outputURL.path) from body \(bounds)")
