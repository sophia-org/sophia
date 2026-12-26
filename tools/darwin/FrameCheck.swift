// This path uses a bitmap context only. It never loads AppKit.
import CoreGraphics
import Foundation

@main enum FrameCheck {
    static func main() {
        do {
            try check()
        } catch {
            FileHandle.standardError.write(Data("Invalid Session snapshots\n".utf8))
            exit(EXIT_FAILURE)
        }
    }

    static func check() throws {
        let frames = try Frame.snapshots(from: .standardInput)
        for (index, image) in frames.enumerated() {
            guard let source = image.dataProvider?.data,
                  let surface = CGContext(data: nil, width: Frame.width, height: Frame.height,
                      bitsPerComponent: 8, bytesPerRow: Frame.stride,
                      space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: Frame.format.rawValue)
            else { throw CocoaError(.fileReadCorruptFile) }
            surface.setBlendMode(.copy)
            surface.draw(image, in: CGRect(x: 0, y: 0, width: Frame.width, height: Frame.height))
            guard let bytes = surface.data else { throw CocoaError(.fileReadCorruptFile) }
            let result = Data(bytes: bytes, count: Frame.size)
            let title = 100 * Frame.stride + (index == 0 ? 60 : 200) * 4
            guard result == source as Data,
                  result.prefix(4).elementsEqual([59, 43, 22, 255]),
                  result[title..<(title + 4)].elementsEqual([78, 173, 249, 255])
            else { throw CocoaError(.fileReadCorruptFile) }
        }
        print("CoreGraphics matched both 640 × 360 BGRA snapshots byte for byte")
    }
}
