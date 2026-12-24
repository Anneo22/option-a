// Draws the icon: an answer sheet with A filled in. Usage: swift icon/make-icon.swift <output folder>
import AppKit

let out = CommandLine.arguments[1]
let sheetTop = NSColor(srgbRed: 0.24, green: 0.40, blue: 0.98, alpha: 1)
let sheetBottom = NSColor(srgbRed: 0.10, green: 0.20, blue: 0.76, alpha: 1)

func letter(_ s: String, _ size: CGFloat, center: CGPoint, color: NSColor) {
    let base = NSFont.systemFont(ofSize: size, weight: .heavy)
    let font = NSFont(descriptor: base.fontDescriptor.withDesign(.rounded)!, size: size)!
    let line = CTLineCreateWithAttributedString(NSAttributedString(string: s, attributes: [.font: font, .foregroundColor: color]))
    let c = NSGraphicsContext.current!.cgContext
    c.textPosition = .zero
    let ink = CTLineGetImageBounds(line, c)  // centred by its ink, not its text box
    c.textPosition = CGPoint(x: center.x - ink.midX, y: center.y - ink.midY)
    CTLineDraw(line, c)
}

func draw(_ pixels: Int) -> Data {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8,
                               samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
                               bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let c = NSGraphicsContext.current!.cgContext
    c.scaleBy(x: CGFloat(pixels) / 1024, y: CGFloat(pixels) / 1024)

    let sheet = NSBezierPath(roundedRect: NSRect(x: 100, y: 100, width: 824, height: 824), xRadius: 186, yRadius: 186)
    c.saveGState()
    c.setShadow(offset: CGSize(width: 0, height: -10), blur: 22, color: NSColor.black.withAlphaComponent(0.28).cgColor)
    sheetBottom.setFill()
    sheet.fill()
    c.restoreGState()
    sheet.addClip()
    NSGradient(starting: sheetTop, ending: sheetBottom)!.draw(in: sheet.bounds, angle: -90)

    let a = CGPoint(x: 440, y: 512), b = CGPoint(x: 962, y: 512), r: CGFloat = 232
    let empty = NSBezierPath(ovalIn: NSRect(x: b.x - r + 13, y: b.y - r + 13, width: 2 * r - 26, height: 2 * r - 26))
    empty.lineWidth = 26
    NSColor.white.withAlphaComponent(0.42).setStroke()
    empty.stroke()
    NSColor.white.setFill()
    NSBezierPath(ovalIn: NSRect(x: a.x - r, y: a.y - r, width: 2 * r, height: 2 * r)).fill()
    letter("A", 330, center: CGPoint(x: a.x, y: a.y + 8), color: sheetBottom)

    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

let set = out + "/AppIcon.iconset"
try! FileManager.default.createDirectory(atPath: set, withIntermediateDirectories: true)
for size in [16, 32, 128, 256, 512] {
    try! draw(size).write(to: URL(fileURLWithPath: "\(set)/icon_\(size)x\(size).png"))
    try! draw(size * 2).write(to: URL(fileURLWithPath: "\(set)/icon_\(size)x\(size)@2x.png"))
}
