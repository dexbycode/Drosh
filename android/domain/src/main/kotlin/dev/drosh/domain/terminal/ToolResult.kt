package dev.drosh.domain.terminal

/** Result of a terminal guest command invocation. */
sealed class ToolResult {

    data class Success(val output: String) : ToolResult()

    data class Error(val message: String, val cause: Throwable? = null) : ToolResult()

    data class Cancelled(val reason: String) : ToolResult()

    data class AwaitingApproval(val approvalId: String) : ToolResult()

    /** True when the result is final; [AwaitingApproval] is parked, not done. */
    val isTerminal: Boolean
        get() = this !is AwaitingApproval

    fun toResponseString(): String = when (this) {
        is Success -> output
        is Error -> "ERROR: $message"
        is Cancelled -> "CANCELLED: $reason"
        is AwaitingApproval -> "AWAITING_APPROVAL: $approvalId"
    }
}
