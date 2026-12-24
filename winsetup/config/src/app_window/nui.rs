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

impl nwg::NativeUi<ui::BoundUi<AppWindow>> for AppWindow {
    fn build_ui(mut window: AppWindow) -> Result<ui::BoundUi<AppWindow>, nwg::NwgError> {
        let mut events: AppWindowEvents = Default::default();
        window.c.build()?;
        events.build(&window.c)?;
        window.init();
        window.c.update_tab_order();

        let handle = window.c.window.handle.clone();
        Ok(ui::BoundUi::bind(window, handle, events.events))
    }
}
