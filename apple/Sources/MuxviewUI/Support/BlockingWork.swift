#if canImport(UIKit)
import Foundation

/// Runs a blocking, synchronous API away from the caller's actor.
///
/// UIKit types are main-actor isolated. An unstructured `Task {}` created
/// from them inherits that actor, so merely making a function `async` does
/// not make SSH, file or decoding work leave the main thread.
enum BlockingWork {
    static func run<Value: Sendable>(
        priority: TaskPriority? = nil,
        _ operation: @escaping @Sendable () throws -> Value
    ) async throws -> Value {
        let worker = Task.detached(priority: priority, operation: operation)
        return try await withTaskCancellationHandler {
            try await worker.value
        } onCancel: {
            worker.cancel()
        }
    }
}
#endif
