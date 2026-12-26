// AppKit frontend for the portable CPU scene example. All events stay local.
import AppKit

protocol FrameSource {
    func frame(_ command: String) throws -> CGImage
}

// A finite replay. There is no live child or input forwarding in this mode.
final class Replay: FrameSource {
    let images: [CGImage]
    var index = 0

    init() throws {
        images = try Frame.snapshots(from: .standardInput)
    }

    func frame(_ command: String) -> CGImage {
        index = command == "reset" ? 0 : (index + 1) % images.count
        return images[index]
    }
}

final class Scene: FrameSource {
    let worker = Process()
    let input = Pipe()
    let output = Pipe()

    init(executable: String) throws {
        worker.executableURL = URL(fileURLWithPath: executable)
        worker.arguments = ["window"]
        worker.standardInput = input
        worker.standardOutput = output
        try worker.run()
    }

    func frame(_ command: String) throws -> CGImage {
        try input.fileHandleForWriting.write(contentsOf: Data((command + "\n").utf8))
        return try Frame.read(from: output.fileHandleForReading)
    }

    func stop() {
        try? input.fileHandleForWriting.close()
        worker.waitUntilExit()
    }
}

@MainActor final class Canvas: NSView {
    let scene: any FrameSource
    var image: CGImage?
    override var acceptsFirstResponder: Bool { true }

    init(_ scene: any FrameSource) {
        self.scene = scene
        super.init(frame: NSRect(x: 0, y: 0, width: Frame.width, height: Frame.height))
    }

    required init?(coder: NSCoder) { nil }

    func show(_ command: String) {
        do {
            image = try scene.frame(command)
            needsDisplay = true
        } catch {
            NSLog("Sophia frame failed %@", String(describing: error))
            NSApp.terminate(nil)
        }
    }

    override func draw(_ rect: NSRect) {
        if let image { NSGraphicsContext.current?.cgContext.draw(image, in: bounds) }
    }

    override func mouseDown(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        guard bounds.contains(p) else { return }
        let x = Int(p.x * CGFloat(Frame.width) / bounds.width)
        let y = Frame.height - 1 - Int(p.y * CGFloat(Frame.height) / bounds.height)
        show("\(x) \(y)")
    }

    override func keyDown(with event: NSEvent) {
        switch event.charactersIgnoringModifiers {
        case " ": show("next")
        case "r": show("reset")
        default: super.keyDown(with: event)
        }
    }
}

@main @MainActor final class Demo: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    static func main() throws {
        guard CommandLine.arguments.count >= 2 else { throw CocoaError(.fileNoSuchFile) }
        let replay = CommandLine.arguments[1] == "--snapshots"
        let scene: any FrameSource
        if replay {
            scene = try Replay()
        } else {
            scene = try Scene(executable: CommandLine.arguments[1])
        }
        defer { (scene as? Scene)?.stop() }
        if CommandLine.arguments.contains("--check") {
            let a = try scene.frame("reset")
            let b = try scene.frame("260 150")
            let c = try scene.frame("reset")
            guard let start = a.dataProvider?.data, let changed = b.dataProvider?.data,
                  let reset = c.dataProvider?.data, !CFEqual(start, changed), CFEqual(start, reset)
            else { throw CocoaError(.fileReadCorruptFile) }
            let app = NSApplication.shared
            app.setActivationPolicy(.prohibited)
            let view = Canvas(scene)
            let window = NSWindow(contentRect: view.bounds, styleMask: .borderless,
                                  backing: .buffered, defer: false)
            window.contentView = view
            view.show("reset")
            guard let bitmap = view.bitmapImageRepForCachingDisplay(in: view.bounds) else {
                throw CocoaError(.fileReadCorruptFile)
            }
            view.cacheDisplay(in: view.bounds, to: bitmap)
            guard !window.isVisible, bitmap.pixelsWide > 0, bitmap.pixelsHigh > 0,
                  let sample = bitmap.colorAt(x: 10, y: 10)?.usingColorSpace(.deviceRGB),
                  sample.blueComponent > sample.redComponent else {
                throw CocoaError(.fileReadCorruptFile)
            }
            print("Hidden AppKit view, BGRA frame, focus change and reset passed")
            return
        }
        let app = NSApplication.shared
        let delegate = Demo()
        app.delegate = delegate
        app.setActivationPolicy(.regular)
        let view = Canvas(scene)
        let window = NSWindow(contentRect: view.bounds, styleMask: [.titled, .closable, .resizable],
                              backing: .buffered, defer: false)
        window.title = replay ? "Sophia Session snapshots  ·  Space to compare" : "Sophia CPU scene  ·  Click to focus  ·  Space to step  ·  R to reset"
        window.contentView = view
        window.contentAspectRatio = view.bounds.size
        window.isReleasedWhenClosed = false
        window.center()
        window.makeFirstResponder(view)
        view.show("reset")
        window.makeKeyAndOrderFront(nil)
        withExtendedLifetime((window, delegate)) { app.run() }
    }
}
