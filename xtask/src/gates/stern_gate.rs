// Copyright 2026 Umberto Gotti <umberto.gotti@umbertogotti.dev>
// Licensed under the MIT License
// SPDX-License-Identifier: MIT

use crate::gates::gate::Gate;
use crate::gates::gate_failure::GateFailure;
use crate::gates::house_rules::house_rules_command::HouseRulesCommand;
use crate::process::command_runner::CommandRunner;

const TOOL: &str = "stern4rust";

pub struct SternGate<'a> {
    command: HouseRulesCommand<'a>,
}

impl<'a> SternGate<'a> {
    pub fn new(
        runner: &'a dyn CommandRunner,
        manifest_path: String,
        packages: Vec<String>,
    ) -> Self {
        Self {
            command: HouseRulesCommand::new(runner, TOOL, manifest_path, packages),
        }
    }
}

impl Gate for SternGate<'_> {
    fn label(&self) -> String {
        String::from("House rules")
    }

    fn run(&self) -> Result<(), GateFailure> {
        self.command.run()
    }
}
