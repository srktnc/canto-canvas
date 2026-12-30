// Stream plan JSON lines in and raw observations out. No tools or shared transcript.
import Foundation
import FoundationModels

struct Trial: Decodable {
    let id: String
    let prompt: String
}
struct Observation: Encodable {
    let id: String
    var inputTokens: Int?
    var outputTokens: Int?
    var elapsedMs: Int?
    var text: String?
    var failure: String?
}

let model = SystemLanguageModel.default
guard model.availability == .available else {
    FileHandle.standardError.write(Data("On-device model unavailable: \(model.availability)\n".utf8))
    exit(1)
}
let encoder = JSONEncoder()
encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
while let line = readLine() {
    let trial = try JSONDecoder().decode(Trial.self, from: Data(line.utf8))
    var result = Observation(id: trial.id)
    let prompt = trial.prompt + " Return concise complete source in fenced code blocks only. No explanations."
    let session = LanguageModelSession(model: model)
    var start: UInt64?
    do {
        result.inputTokens = try await model.tokenCount(for: prompt)
        let request = DispatchTime.now().uptimeNanoseconds
        start = request
        let response = try await session.respond(
            to: prompt, options: GenerationOptions(samplingMode: .greedy, maximumResponseTokens: 768)
        )
        result.elapsedMs = Int((DispatchTime.now().uptimeNanoseconds - request) / 1_000_000)
        result.text = response.content
        result.outputTokens = try await model.tokenCount(for: response.content)
    } catch {
        if let start, result.elapsedMs == nil {
            result.elapsedMs = Int((DispatchTime.now().uptimeNanoseconds - start) / 1_000_000)
        }
        result.failure = String(describing: error)
    }
    FileHandle.standardOutput.write(try encoder.encode(result) + Data([10]))
}
