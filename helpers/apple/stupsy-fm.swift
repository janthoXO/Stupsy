// Runs Apple's on-device model for stupsyd. The contract, including the arguments and exit codes, is
// proto/stupsy/helper/v1/helper.proto; a test in helper_model.rs checks these structs against it.

import Foundation
import FoundationModels

struct GenerateRequest: Decodable {
    let instructions: String
    let prompt: String
}

@Generable
struct GenerateResponse: Encodable {
    @Guide(description: "The remark for the user.")
    let text: String
    @Guide(description: "The remark for other people, or empty if the instructions say so.")
    let shareableText: String
    @Guide(description: "A one-sentence diagnosis, or empty if the instructions say so.")
    let diagnosis: String
    @Guide(description: "One concrete next step, or empty if the instructions say so.")
    let nextStep: String
}

@main
struct StupsyFM {
    static func main() async {
        guard case .available = SystemLanguageModel.default.availability else {
            exit(1)
        }
        if CommandLine.arguments.contains("--check") {
            exit(0)
        }

        let input = FileHandle.standardInput.readDataToEndOfFile()
        guard let request = try? JSONDecoder().decode(GenerateRequest.self, from: input) else {
            exit(2)
        }
        do {
            let session = LanguageModelSession(instructions: request.instructions)
            let reply = try await session.respond(
                to: request.prompt, generating: GenerateResponse.self)
            FileHandle.standardOutput.write(try JSONEncoder().encode(reply.content))
        } catch {
            exit(3)
        }
    }
}
