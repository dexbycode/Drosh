package dev.drosh.feature.agent.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.domain.agent.LlmProvider
import dev.drosh.feature.agent.ui.components.ProviderPicker
import dev.drosh.theme.DroshBackground
import dev.drosh.theme.DroshSurface
import dev.drosh.theme.DroshText
import dev.drosh.ui.DroshIcons
import dev.drosh.ui.R
import dev.drosh.ui.components.IconAction
import dev.drosh.ui.components.TOUCH_TARGET

/** The full-screen provider picker. */
@Composable
internal fun ProviderPickerScreen(
    providers: List<LlmProvider>,
    selectedId: String?,
    onSelect: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(DroshBackground),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(DroshSurface)
                .statusBarsPadding()
                .heightIn(min = TOUCH_TARGET)
                .padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconAction(
                icon = DroshIcons.ArrowLeft,
                contentDescription = stringResource(R.string.action_back),
                onClick = onDismiss,
            )
            Spacer(Modifier.width(8.dp))
            Text(
                text = stringResource(R.string.agent_settings_provider_select),
                fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold,
                color = DroshText,
            )
        }

        Box(modifier = Modifier.weight(1f)) {
            ProviderPicker(
                providers = providers,
                selectedId = selectedId,
                onSelect = onSelect,
            )
        }
    }
}
