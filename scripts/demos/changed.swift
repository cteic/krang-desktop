// Puts a caption under each kept picture, for the "how it changed" GIF.
// `changed.sh` runs it and names the pictures.
//
//   swift changed.swift <picture> <out.png> <when> <what> [x,y,w,h ...]
//
// Each box at the end is painted over. The oldest pictures were taken before
// the made-up home folder, so a prompt and a path in them name a machine.
import AppKit

let words = CommandLine.arguments
let picture = NSImage(contentsOfFile: words[1])!
let (width, height, bar) = (1280, 800, 72)
let canvas = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height + bar, bitsPerSample: 8,
    samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
    bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: canvas)

func paint(_ shade: CGFloat, _ box: NSRect) {
    NSColor(deviceWhite: shade, alpha: 1).setFill()
    box.fill()
}

paint(0.07, NSRect(x: 0, y: 0, width: width, height: height + bar))
// From the top, whatever the picture's own height.
let drawn = picture.representations[0]
let tall = width * drawn.pixelsHigh / drawn.pixelsWide
picture.draw(in: NSRect(x: 0, y: height + bar - tall, width: width, height: tall))
for box in words.dropFirst(5) {
    let part = box.split(separator: ",").map { Int($0)! }
    paint(0.2, NSRect(x: part[0], y: height + bar - part[1] - part[3], width: part[2], height: part[3]))
}
func write(_ text: String, _ size: CGFloat, _ weight: NSFont.Weight, _ shade: CGFloat, _ x: CGFloat) {
    let look: [NSAttributedString.Key: Any] = [
        .font: NSFont.systemFont(ofSize: size, weight: weight),
        .foregroundColor: NSColor(deviceWhite: shade, alpha: 1),
    ]
    text.draw(at: NSPoint(x: x, y: 22), withAttributes: look)
}
paint(0.12, NSRect(x: 0, y: 0, width: width, height: bar))
write(words[3], 22, .semibold, 1, 24)
write(words[4], 22, .regular, 0.8, 250)
NSGraphicsContext.current!.flushGraphics()
try! canvas.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: words[2]))
