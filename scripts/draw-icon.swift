// Draws the app's icon and the menu bar mark: a K made of three panes, with
// the accent bar the app puts beside the open row.
//
//   swift scripts/draw-icon.swift assets/icon
import AppKit

let folder = URL(fileURLWithPath: CommandLine.arguments[1])

func color(_ hex: Int) -> CGColor {
    let part = { (shift: Int) in CGFloat((hex >> shift) & 0xff) / 255 }
    return CGColor(srgbRed: part(16), green: part(8), blue: part(0), alpha: 1)
}

func picture(_ side: Int, to name: String, _ draw: (CGContext) -> Void) {
    let space = CGColorSpace(name: CGColorSpace.sRGB)!
    let context = CGContext(
        data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0,
        space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    context.scaleBy(x: CGFloat(side) / 1024, y: CGFloat(side) / 1024)
    draw(context)
    let image = NSBitmapImageRep(cgImage: context.makeImage()!)
    let data = image.representation(using: .png, properties: [:])!
    try! data.write(to: folder.appendingPathComponent(name))
}

// The arms of the K, as one stroke with round joins, and its stem.
func mark(_ context: CGContext, in box: CGRect, weight: CGFloat, stem: CGColor, arms: CGColor) {
    let x = { (part: CGFloat) in box.minX + box.width * part }
    let y = { (part: CGFloat) in box.minY + box.height * part }
    context.setLineCap(.round)
    context.setLineJoin(.round)
    context.setLineWidth(weight)
    context.setStrokeColor(arms)
    context.move(to: CGPoint(x: x(1), y: y(1)))
    context.addLine(to: CGPoint(x: x(0.42), y: y(0.5)))
    context.addLine(to: CGPoint(x: x(1), y: y(0)))
    context.strokePath()
    context.setStrokeColor(stem)
    context.move(to: CGPoint(x: x(0), y: y(0)))
    context.addLine(to: CGPoint(x: x(0), y: y(1)))
    context.strokePath()
}

picture(1024, to: "icon.png") { context in
    // Apple's grid: an 824 point tile in a 1024 point square, with a shadow.
    let tile = CGRect(x: 100, y: 100, width: 824, height: 824)
    let shape = CGPath(
        roundedRect: tile, cornerWidth: 186, cornerHeight: 186, transform: nil)
    context.saveGState()
    context.setShadow(
        offset: CGSize(width: 0, height: -12), blur: 28,
        color: CGColor(gray: 0, alpha: 0.35))
    context.addPath(shape)
    context.setFillColor(color(0x201d26))
    context.fillPath()
    context.restoreGState()
    context.saveGState()
    context.addPath(shape)
    context.clip()
    let shades = [color(0x3d2a44), color(0x17131d)] as CFArray
    let gradient = CGGradient(
        colorsSpace: CGColorSpace(name: CGColorSpace.sRGB)!, colors: shades, locations: [0, 1])!
    context.drawLinearGradient(
        gradient, start: CGPoint(x: 512, y: 924), end: CGPoint(x: 512, y: 100), options: [])
    context.restoreGState()
    mark(
        context, in: CGRect(x: 374, y: 336, width: 290, height: 352), weight: 92,
        stem: color(0xf09bd0), arms: color(0xece8f1))
}

// The menu bar tints a black picture with clear around it.
picture(36, to: "menu-bar.png") { context in
    let black = CGColor(gray: 0, alpha: 1)
    mark(
        context, in: CGRect(x: 280, y: 210, width: 480, height: 604), weight: 150,
        stem: black, arms: black)
}
