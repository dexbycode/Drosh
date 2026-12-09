package dev.drosh.terminal.session

/**
 * The outcome of running one command in the guest without a terminal.
 *
 * Success carries the combined output; Error carries why the command did not
 * run or did not finish. Kept in `:terminal` beside the one caller that
 * remains — the settings working-directory picker, which lists directories
 * through the guest — now that the agent's shell tool is gone.
 */
sealed interface GuestCommandResult {

    data class Success(val output: String) : GuestCommandResult

    data class Error(val message: String) : GuestCommandResult
}
