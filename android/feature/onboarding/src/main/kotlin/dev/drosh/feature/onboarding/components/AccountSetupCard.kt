package dev.drosh.feature.onboarding.components

import dev.drosh.feature.onboarding.label

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.domain.terminal.SetupAccountProblem
import dev.drosh.domain.terminal.SetupPreferences
import dev.drosh.designsystem.theme.DroshBorderSubtle
import dev.drosh.designsystem.theme.DroshError
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshSurface
import dev.drosh.designsystem.theme.DroshText
import dev.drosh.designsystem.theme.DroshTextMuted
import dev.drosh.designsystem.theme.DroshTextSecondary
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.designsystem.icons.DroshIcons
import dev.drosh.designsystem.R

/**
 * The only input onboarding asks for: the account inside the Ubuntu guest.
 *
 * The values belong to the view model, not to this composable's saved state.
 * Only the two "has this field been edited" flags are saveable. In particular,
 * [SetupPreferences.password] is never passed to `rememberSaveable`, an Intent
 * or a preference store.
 */
@Composable
fun AccountSetupCard(
    account: SetupPreferences,
    onUserNameChange: (String) -> Unit,
    onPasswordChange: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    var userNameEdited by rememberSaveable { mutableStateOf(false) }
    var passwordEdited by rememberSaveable { mutableStateOf(false) }
    var passwordVisible by rememberSaveable { mutableStateOf(false) }

    val userNameError = account.userNameProblem.takeIf { userNameEdited }
    val passwordError = account.passwordProblem.takeIf { passwordEdited }

    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(DroshSurface)
            .border(1.dp, DroshBorderSubtle, RoundedCornerShape(16.dp))
            .padding(16.dp),
    ) {
        Text(
            text = stringResource(R.string.setup_account_title),
            style = TextStyle(
                fontFamily = LocalFontSet.current.sans,
                fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold,
            ),
            color = DroshText,
            modifier = Modifier.semantics { heading() },
        )
        Spacer(modifier = Modifier.height(4.dp))
        Text(
            text = stringResource(R.string.setup_account_subtitle),
            style = TextStyle(
                fontFamily = LocalFontSet.current.sans,
                fontSize = 13.sp,
                lineHeight = 19.sp,
            ),
            color = DroshTextSecondary,
        )

        Spacer(modifier = Modifier.height(16.dp))

        OutlinedTextField(
            value = account.userName,
            onValueChange = {
                userNameEdited = true
                onUserNameChange(it)
            },
            modifier = Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.setup_username_label)) },
            placeholder = { Text(stringResource(R.string.setup_username_placeholder)) },
            supportingText = {
                FieldMessage(
                    text = userNameError?.let { accountProblemText(it) }
                        ?: stringResource(R.string.setup_username_hint),
                    isError = userNameError != null,
                )
            },
            isError = userNameError != null,
            singleLine = true,
            textStyle = fieldTextStyle(),
            keyboardOptions = KeyboardOptions(
                keyboardType = KeyboardType.Ascii,
                imeAction = ImeAction.Next,
            ),
            colors = accountFieldColors(),
        )

        Spacer(modifier = Modifier.height(8.dp))

        OutlinedTextField(
            value = account.password,
            onValueChange = {
                passwordEdited = true
                onPasswordChange(it)
            },
            modifier = Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.setup_password_label)) },
            placeholder = { Text(stringResource(R.string.setup_password_placeholder)) },
            supportingText = {
                FieldMessage(
                    text = passwordError?.let { accountProblemText(it) }
                        ?: stringResource(R.string.setup_password_hint),
                    isError = passwordError != null,
                )
            },
            isError = passwordError != null,
            singleLine = true,
            textStyle = fieldTextStyle(),
            visualTransformation = if (passwordVisible) {
                VisualTransformation.None
            } else {
                PasswordVisualTransformation()
            },
            keyboardOptions = KeyboardOptions(
                keyboardType = KeyboardType.Password,
                imeAction = ImeAction.Done,
            ),
            trailingIcon = {
                IconButton(
                    onClick = { passwordVisible = !passwordVisible },
                    modifier = Modifier.size(48.dp),
                ) {
                    Icon(
                        imageVector = if (passwordVisible) DroshIcons.EyeOff else DroshIcons.Eye,
                        contentDescription = stringResource(
                            if (passwordVisible) {
                                R.string.setup_password_hide
                            } else {
                                R.string.setup_password_show
                            },
                        ),
                        tint = DroshTextSecondary,
                        modifier = Modifier.size(20.dp),
                    )
                }
            },
            colors = accountFieldColors(),
        )

        Spacer(modifier = Modifier.height(12.dp))
        Text(
            text = stringResource(R.string.setup_account_privacy_note),
            style = TextStyle(
                fontFamily = LocalFontSet.current.sans,
                fontSize = 12.sp,
                lineHeight = 18.sp,
            ),
            color = DroshTextMuted,
        )
    }
}

@Composable
private fun FieldMessage(text: String, isError: Boolean) {
    Text(
        text = text,
        color = if (isError) DroshError else DroshTextMuted,
        style = TextStyle(
            fontFamily = LocalFontSet.current.sans,
            fontSize = 12.sp,
            lineHeight = 17.sp,
        ),
        modifier = if (isError) {
            Modifier.semantics { liveRegion = LiveRegionMode.Polite }
        } else {
            Modifier
        },
    )
}

@Composable
private fun fieldTextStyle() = TextStyle(
    fontFamily = LocalFontSet.current.mono,
    fontSize = 15.sp,
)

@Composable
private fun accountFieldColors() = OutlinedTextFieldDefaults.colors(
    focusedTextColor = DroshText,
    unfocusedTextColor = DroshText,
    focusedBorderColor = DroshPrimary,
    unfocusedBorderColor = DroshBorderSubtle,
    focusedLabelColor = DroshPrimary,
    unfocusedLabelColor = DroshTextSecondary,
    cursorColor = DroshPrimary,
    focusedSupportingTextColor = DroshTextMuted,
    unfocusedSupportingTextColor = DroshTextMuted,
    errorSupportingTextColor = DroshError,
)

@Composable
private fun accountProblemText(problem: SetupAccountProblem): String = when (problem) {
    SetupAccountProblem.UserNameInvalid -> stringResource(R.string.setup_username_error_invalid)
    SetupAccountProblem.UserNameReserved -> stringResource(R.string.setup_username_error_reserved)
    SetupAccountProblem.PasswordTooShort -> stringResource(R.string.setup_password_error_short)
    SetupAccountProblem.PasswordTooLong -> stringResource(R.string.setup_password_error_long)
    SetupAccountProblem.PasswordHasLineBreak -> stringResource(R.string.setup_password_error_linebreak)
}
