/*
 * Copyright 2025, DuckDB Labs
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 * http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

use super::*;

impl nwg::NativeUi<ui::BoundUi<LoadDsnsDialog>> for LoadDsnsDialog {
    fn build_ui(mut dialog: LoadDsnsDialog) -> Result<ui::BoundUi<LoadDsnsDialog>, nwg::NwgError> {
        let mut events: LoadDsnsDialogEvents = Default::default();
        dialog.c.build()?;
        events.build(&dialog.c)?;
        dialog.init();
        dialog.c.update_tab_order();

        let handle = dialog.c.window.handle.clone();
        Ok(ui::BoundUi::bind(dialog, handle, events.events))
    }
}
