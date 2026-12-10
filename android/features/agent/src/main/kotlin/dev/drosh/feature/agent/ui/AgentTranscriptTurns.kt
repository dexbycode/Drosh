package dev.drosh.feature.agent.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import dev.drosh.domain.agent.ApprovalDecision
import dev.drosh.domain.agent.ChatMessage

/**
 * A stable key for a row.
 *
 * A turn is keyed by its prompt: the steps under it change on every token, and a
 * key built from a turn's contents would make Compose tear the row down and
 * rebuild it while the answer streams.
 */

internal fun rowKey(row: TranscriptRow): String = when (row) {
    is TranscriptRow.Turn -> "t_${row.prompt.id}"
    is TranscriptRow.Single -> "m_${row.message.id}"
}

/**
 * One row of the transcript.
 *
 * A turn is a prompt and everything the model did about it: the tool pills, the
 * reasoning, the answer. Grouping on the prompt rather than on the tool calls
 * keeps the conversation reading as a conversation — the user asked, the agent
 * worked, the agent answered — and it is what makes the prompt bubble
 * inescapable: it is the first thing in its row, and nothing is drawn above it.
 *
 * [Single] is anything outside a turn: the reasoning that arrived before a prompt
 * was ever sent, or a notice raised by something that was not the model
 * answering a question.
 */
internal sealed interface TranscriptRow {

    data class Turn(
        val prompt: ChatMessage.User,
        val steps: List<ChatMessage>,
    ) : TranscriptRow

    data class Single(val message: ChatMessage) : TranscriptRow
}

/**
 * Walks the transcript into turns.
 *
 * Computed here rather than in the transcript because it is a property of what is
 * on screen: the grouping is what the user reads, so it has to agree with what
 * the list is about to draw.
 *
 * Every prompt starts a turn, including one with no answer under it yet — a turn
 * that is still running shows its prompt and whatever has arrived so far, which
 * is the one moment the prompt most needs to be on screen.
 */
internal fun groupTranscript(messages: List<ChatMessage>): List<TranscriptRow> {
    val rows = mutableListOf<TranscriptRow>()
    var index = 0
    while (index < messages.size) {
        val message = messages[index]
        if (message !is ChatMessage.User) {
            rows += TranscriptRow.Single(message)
            index += 1
            continue
        }
        var cursor = index + 1
        while (cursor < messages.size && messages[cursor] !is ChatMessage.User) {
            cursor += 1
        }
        rows += TranscriptRow.Turn(
            prompt = message,
            steps = messages.subList(index + 1, cursor).toList(),
        )
        index = cursor
    }
    return rows
}

/**
 * A turn: the prompt, and everything the agent did about it.
 *
 * ## The prompt is always drawn
 *
 * It used to be one row among the rest, which meant a turn that ran fifteen tools
 * pushed the question it was answering off the top of the screen, and the user
 * had to scroll back to remember what they had asked. Now the prompt is the row's
 * own header, so it cannot be separated from its answer: the answer lands
 * directly under the question that earned it, and the answer's quick actions land
 * directly under that.
 *
 * ## The flow this buys
 *
 * Message, then the model's work, then the answer, then the answer's quick
 * actions — in one row, in that order, for every turn on the screen.
 *
 * The steps are tighter than the gap between turns, 8dp rather than the list's
 * 18, so what one prompt caused reads as one thing while a new prompt is what
 * starts a new thought.
 */
@Composable
internal fun TurnBlock(
    prompt: ChatMessage.User,
    steps: List<ChatMessage>,
    onAnswer: (String, ApprovalDecision) -> Unit,
    onCopy: (String) -> Unit,
    onShare: (String) -> Unit,
    onRetry: () -> Unit,
    /** Edits what the user sent: the draft comes back for another go. */
    onEdit: (String) -> Unit,
    onInspectTool: (ChatMessage.ToolCall) -> Unit,
) {
    Column(modifier = Modifier.fillMaxWidth()) {
        UserBubble(prompt, onCopy = onCopy, onShare = onShare, onEdit = onEdit)

        if (steps.isEmpty()) return@Column

        Spacer(Modifier.height(8.dp))

        Column(
            modifier = Modifier.fillMaxWidth(),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            steps.forEach { step ->
                MessageRow(
                    message = step,
                    onAnswer = onAnswer,
                    onCopy = onCopy,
                    onShare = onShare,
                    onRetry = onRetry,
                    onEdit = onEdit,
                    onInspectTool = onInspectTool,
                )
            }
        }
    }
}
