package dev.drosh.data.terminal

import dev.drosh.domain.terminal.SubmitBlockCommandUseCase
import dev.drosh.terminal.session.EngineBlockBridge
import dev.drosh.terminal.session.TerminalSessionCoordinator
import javax.inject.Inject
import javax.inject.Singleton

/**
 * Writes a command string into the currently focused terminal pane and tells
 * the [EngineBlockBridge] to expect the shell's echo of that command on the next
 * output line.
 *
 * CR is used as the line terminator because PTYs expect CR (Enter key) to
 * dispatch a command.
 */
@Singleton
class TerminalSubmitBlockCommandUseCase @Inject constructor(
    private val terminalManager: TerminalSessionCoordinator,
    private val blockEngineWire: EngineBlockBridge,
) : SubmitBlockCommandUseCase {

    override suspend fun submit(command: String) {
        if (command.isBlank()) return
        if (terminalManager.focusedTerminal() == null) return
        blockEngineWire.onCommandSubmitted(command)
        terminalManager.writeToFocused((command + "\r").toByteArray())
    }

    override suspend fun submitRaw(line: String) {
        if (line.isEmpty()) return
        if (terminalManager.focusedTerminal() == null) return
        // No onCommandSubmitted, so no block is opened and no echo is pending.
        terminalManager.writeToFocused((line + "\r").toByteArray())
    }
}
