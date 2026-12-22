package app.local1st.muxview.ui

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/** Material's loading indicator, which turns only on a page in view: an endless animation on a hidden one would keep the window drawing. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun LoadingIndicator(modifier: Modifier = Modifier) {
    if (LocalOpenPlace.current.shown) {
        androidx.compose.material3.LoadingIndicator(modifier)
    } else {
        Spacer(modifier.size(48.dp))
    }
}
