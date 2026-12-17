package dev.drosh.data.di

import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import dev.drosh.domain.input.keyrow.KeyRowPort
import dev.drosh.terminal.session.TerminalSessionCoordinator
import dev.drosh.terminal.session.input.TerminalKeyRow
import javax.inject.Singleton

/**
 * Wires the modifier key row's terminal-side singleton.
 *
 * Lives in `:data` because `:terminal` does not apply Hilt's plugin. One port
 * is shared by the live bar and the settings editor: both are looking at the
 * same Rust catalog and the same per-session sticky state.
 */
@Module
@InstallIn(SingletonComponent::class)
object TerminalInputModule {

    @Provides
    @Singleton
    fun provideKeyRowPort(manager: TerminalSessionCoordinator): KeyRowPort = TerminalKeyRow(manager)
}