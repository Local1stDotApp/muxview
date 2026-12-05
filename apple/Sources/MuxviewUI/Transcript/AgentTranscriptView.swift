#if canImport(UIKit)
import MuxviewCore
import UIKit

/// A session's log as the conversation the agent screens show, for an app's
/// own viewer of log files: the same turns, folds and tool runs.
@MainActor
public final class AgentTranscriptView: UIView {
    private let transcriptView: TranscriptView

    public init(transcript: SessionTranscript) {
        transcriptView = TranscriptView(transcript: transcript)
        super.init(frame: .zero)
        transcriptView.translatesAutoresizingMaskIntoConstraints = false
        addSubview(transcriptView)
        NSLayoutConstraint.activate([
            transcriptView.topAnchor.constraint(equalTo: topAnchor),
            transcriptView.bottomAnchor.constraint(equalTo: bottomAnchor),
            transcriptView.leadingAnchor.constraint(equalTo: leadingAnchor),
            transcriptView.trailingAnchor.constraint(equalTo: trailingAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    /// The list the conversation scrolls in, for the viewer's floating bars.
    public var scrollView: UIScrollView { transcriptView.scrollView }
}
#endif
