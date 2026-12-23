package dev.drosh.feature.settings

import dev.drosh.designsystem.components.SettingsSegmented

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import dev.drosh.domain.font.TerminalFontCatalog
import dev.drosh.domain.settings.DroshSettings
import dev.drosh.domain.settings.ThemeMode
import dev.drosh.designsystem.icons.DroshIcons
import dev.drosh.designsystem.R

/**
 * The app's own half: how it looks, what it speaks, and where its data lives.
 *
 * ## Why one screen
 *
 * Appearance, the backdrop and the language were three screens behind three
 * rows, and each of them was four to seven rows long. A settings app with more
 * rooms than furniture is a settings app you search instead of browse. They are
 * one screen now, in the order a person meets them: the theme, the font, the
 * picture behind it, the language, and the backup that takes the lot with it.
 */
@Composable
fun GeneralCategory(
    settings: DroshSettings,
    onBack: () -> Unit,
    onUpdate: OnSettingsUpdate,
    onOpenThemeStore: () -> Unit,
    onOpenFontStore: () -> Unit,
    onOpenBackupRestore: () -> Unit,
    viewModel: SettingsViewModel,
) {
    SettingsCategoryScreen(
        title = stringResource(R.string.settings_category_general),
        onBack = onBack,
    ) {
        SettingsGroupColumn(
            label = stringResource(R.string.settings_section_appearance),
            items = 3,
        ) { index, cap ->
            // The theme row leads: it is the one appearance setting that
            // rewrites the other twenty-two, and burying it below the theme
            // and font rows is why nobody found it.
            if (index == 0) {
                SettingsTile(
                    cap = cap,
                    title = stringResource(R.string.settings_theme_store),
                    icon = DroshIcons.Palette,
                    supporting = settings.terminal.themeId.ifBlank {
                        stringResource(R.string.settings_theme_active_none)
                    },
                    onClick = onOpenThemeStore,
                ) { SettingsChevron() }
                return@SettingsGroupColumn
            }
            when (index) {
                1 -> SettingsTile(
                    cap = cap,
                    stacked = true,
                    title = stringResource(R.string.settings_theme),
                    icon = DroshIcons.Sun,
                    supporting = when (settings.appearance.themeMode) {
                        ThemeMode.System -> stringResource(R.string.settings_theme_system_desc)
                        ThemeMode.Light -> stringResource(R.string.settings_theme_light_desc)
                        ThemeMode.Dark -> stringResource(R.string.settings_theme_dark_desc)
                    },
                ) {
                    SettingsSegmented(
                        options = listOf(
                            ThemeMode.System to stringResource(R.string.settings_theme_auto),
                            ThemeMode.Light to stringResource(R.string.settings_theme_light),
                            ThemeMode.Dark to stringResource(R.string.settings_theme_dark),
                        ),
                        selected = settings.appearance.themeMode,
                        onSelect = { mode ->
                            onUpdate { it.copy(appearance = it.appearance.copy(themeMode = mode)) }
                        },
                    )
                }

                // The terminal's face, which is a shelf rather than a list: a
                // downloaded font is a file with a licence, and the store is
                // where the user picks one.
                2 -> SettingsTile(
                    cap = cap,
                    title = stringResource(R.string.settings_font_store),
                    icon = DroshIcons.Type,
                    supporting = TerminalFontCatalog.byId(settings.appearance.terminalFontId)
                        ?.name
                        ?: stringResource(R.string.settings_font_store_bundled),
                    onClick = onOpenFontStore,
                ) { SettingsChevron() }

                // The session rows on a surface left with the session list: the
                // drawer is a dashboard now, and the row that shaped rows it no
                // longer draws was a switch that changed nothing.
            }
        }

        Spacer(Modifier.height(GROUP_GAP))

        BackgroundSection(settings = settings, onUpdate = onUpdate, viewModel = viewModel)

        Spacer(Modifier.height(GROUP_GAP))

        LanguageSection(settings = settings, onUpdate = onUpdate)

        Spacer(Modifier.height(GROUP_GAP))

        SettingsGroupColumn(label = null, items = 1) { _, cap ->
            SettingsTile(
                cap = cap,
                title = stringResource(R.string.settings_backup_title),
                icon = DroshIcons.Archive,
                supporting = stringResource(R.string.settings_backup_supporting),
                onClick = onOpenBackupRestore,
            ) { SettingsChevron() }
        }
    }
}
