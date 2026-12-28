import CoreGraphics
import Foundation
import ImageIO

struct Pixels {
    let w: Int
    let h: Int
    let rgba: [UInt8]
    init(_ frame: CGImage) {
        w = frame.width
        h = frame.height
        let ctx = CGContext(
            data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
            space: CGColorSpace(name: CGColorSpace.sRGB)!,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        ctx.draw(frame, in: CGRect(x: 0, y: 0, width: w, height: h))
        rgba = Array(
            UnsafeBufferPointer(start: ctx.data!.assumingMemoryBound(to: UInt8.self), count: 4 * w * h))
    }
}
func source(_ path: String) -> CGImageSource {
    CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil)!
}
func load(_ path: String) -> Pixels {
    Pixels(
        CGImageSourceCreateImageAtIndex(source(CommandLine.arguments[1] + "/" + path + ".png"), 0, nil)!
    )
}
let ico = source("art/AppIcon.ico")
let before = load("before")
let after = load("taskbar")
let exe = load("exe")
precondition(before.w == after.w && before.h == after.h)
var best = 0.0
var beforeMatch = 0.0
var exeMatch = 0.0
for i in 0..<CGImageSourceGetCount(ico) {
    let logo = Pixels(CGImageSourceCreateImageAtIndex(ico, i, nil)!)
    let n = logo.w
    // Ignore translucent edge pixels blended with the taskbar background.
    let mask = (0..<(n * n)).filter { logo.rgba[4 * $0 + 3] > 249 }
    func compare(_ rect: Pixels, _ x: Int, _ y: Int) -> Double {
        var good = 0
        for p in mask {
            let q = 4 * ((y + p / n) * rect.w + x + p % n)
            if (0..<3).allSatisfy({ abs(Int(logo.rgba[4 * p + $0]) - Int(rect.rgba[q + $0])) < 24 }) {
                good += 1
            }
        }
        return Double(good) / Double(mask.count)
    }
    if n == exe.w && n == exe.h { exeMatch = compare(exe, 0, 0) }
    if n > after.h || n > after.w { continue }
    for y in 0...(after.h - n) {
        for x in 0...(after.w - n) {
            let center = 4 * ((y + n * 2 / 5) * after.w + x + n / 2)
            if Int(after.rgba[center + 2]) - Int(after.rgba[center + 1]) < 55 { continue }
            let match = compare(after, x, y)
            if match > best {
                best = match
                beforeMatch = compare(before, x, y)
            }
        }
    }
}
print("EXE", exeMatch, "Taskbar before", beforeMatch, "after", best)
precondition(exeMatch > 0.95 && best > 0.9 && beforeMatch < 0.5, "Check the EXE and taskbar screenshots")
