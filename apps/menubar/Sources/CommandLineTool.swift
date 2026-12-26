import Foundation

let product = "Earbeat"
let versionKey = "AppReleaseVersion"

/// The Rust command inside the app. It also runs the engine.
func cliURL() -> URL {
    Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/earbeat")
}

struct CommandResult {
    let code: Int32
    let output: String
}

func runCLI(_ arguments: [String], completion: @escaping @MainActor (CommandResult) -> Void) {
    DispatchQueue.global(qos: .utility).async {
        let process = Process()
        process.executableURL = cliURL()
        process.arguments = arguments
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = pipe
        let result: CommandResult
        do {
            try process.run()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            result = CommandResult(code: process.terminationStatus, output: String(decoding: data, as: UTF8.self))
        } catch {
            result = CommandResult(code: 1, output: error.localizedDescription)
        }
        DispatchQueue.main.async { completion(result) }
    }
}
