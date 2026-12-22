package dev.drosh.feature.onboarding.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.designsystem.R
import dev.drosh.feature.onboarding.theme.SetupPalette

@Composable
fun RecoveryLogPeek(lines: List<String>, modifier: Modifier = Modifier) {
    val state = rememberLazyListState()
    Box(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 140.dp, max = 220.dp)
            .clip(RoundedCornerShape(10.dp))
            .background(SetupPalette.Surface)
            .border(
                width = 1.dp,
                color = SetupPalette.Outline,
                shape = RoundedCornerShape(10.dp),
            ),
    ) {
        if (lines.isEmpty()) {
            Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(
                    text = stringResource(R.string.setup_no_logs),
                    color = SetupPalette.TextMuted,
                )
            }
        } else {
            LazyColumn(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 12.dp, vertical = 10.dp),
                state = state,
                verticalArrangement = Arrangement.spacedBy(1.dp),
            ) {
                items(items = lines, key = { it.hashCode() }) { line ->
                    Text(
                        text = line,
                        color = SetupPalette.MonoLog,
                        style = TextStyle(
                            fontFamily = LocalFontSet.current.mono,
                            fontSize = 11.sp,
                        ),
                    )
                }
            }
        }
    }
}
