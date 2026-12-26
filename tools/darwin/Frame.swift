// The interactive CPU scene and the headless snapshot check share this decoder.
import Foundation
import CoreGraphics

enum Frame {
    static let width = 640
    static let height = 360
    static let stride = width * 4
    static let size = stride * height
    static let format: CGBitmapInfo = [
        .byteOrder32Little,
        CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue)
    ]

    static func read(from stream: FileHandle) throws -> CGImage {
        var pixels = Data()
        pixels.reserveCapacity(size)
        while pixels.count < size {
            guard let bytes = try stream.read(upToCount: size - pixels.count),
                  !bytes.isEmpty else { throw CocoaError(.fileReadCorruptFile) }
            pixels.append(bytes)
        }
        guard let provider = CGDataProvider(data: pixels as CFData),
              let result = CGImage(width: width, height: height,
                  bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: stride,
                  space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: format,
                  provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
        else { throw CocoaError(.fileReadCorruptFile) }
        return result
    }

    static func snapshots(from stream: FileHandle) throws -> [CGImage] {
        let pair = try [read(from: stream), read(from: stream)]
        guard try stream.read(upToCount: 1)?.isEmpty != false,
              let first = pair[0].dataProvider?.data,
              let second = pair[1].dataProvider?.data,
              !CFEqual(first, second) else { throw CocoaError(.fileReadCorruptFile) }
        return pair
    }
}
