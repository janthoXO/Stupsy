import Foundation
import FoundationModels

struct Request: Decodable {
    let action: String
    let stuck_kind: String
    let app_name: String
    let window_title: String
    let idle_seconds: UInt64
    let revisit_count: UInt32
    let recent_quips: [String]
}

@Generable
struct GuidedReply: Encodable {
    @Guide(description: "A concise, dry, deadpan 1-2 sentence remark grounded in the user's activity. No exclamation marks or emojis.")
    let message: String
    @Guide(description: "Optional 1-sentence diagnosis when action is OfferHelp, otherwise empty.")
    let diagnosis: String
    @Guide(description: "Optional 1 concrete next step when action is OfferHelp, otherwise empty.")
    let next_step: String
}

@main
struct StupsyFM {
    static func main() async {
        if CommandLine.arguments.contains("--check") {
            switch SystemLanguageModel.default.availability {
            case .available:
                exit(0)
            default:
                exit(1)
            }
        }

        guard case .available = SystemLanguageModel.default.availability else {
            exit(1)
        }

        let inputData = FileHandle.standardInput.readDataToEndOfFile()
        guard let req = try? JSONDecoder().decode(Request.self, from: inputData) else {
            exit(2)
        }

        let instructions = """
        You are Stupsy, a minimalist, observant desktop buddy.
        Tone: dry, deadpan, understated, helpful without being peppy.
        Never use exclamation marks or emojis.
        Avoid repeating these recent remarks: \(req.recent_quips.joined(separator: " | "))
        """

        let session = LanguageModelSession(instructions: instructions)
        let prompt = """
        Action: \(req.action)
        Pattern: \(req.stuck_kind)
        App: \(req.app_name)
        Window: \(req.window_title)
        Idle seconds: \(req.idle_seconds)
        Revisit count: \(req.revisit_count)
        """

        do {
            let reply = try await session.respond(to: prompt, generating: GuidedReply.self)
            let out = try JSONEncoder().encode(reply.content)
            FileHandle.standardOutput.write(out)
        } catch {
            exit(3)
        }
    }
}
