// Copyright 2026 Umberto Gotti <umberto.gotti@umbertogotti.dev>
// Licensed under the MIT License
// SPDX-License-Identifier: MIT

use crate::gates::gate_failure::GateFailure;
use crate::process::command_runner::CommandRunner;

const RULE_BROKEN: i32 = 2;

// A house-rules tool -- stern4rust, grout4rust or shuck4rust -- run as a cargo
// subcommand over the packages named. The three share their exit codes, so one
// reading serves the three gates.
pub struct HouseRulesCommand<'a> {
    runner: &'a dyn CommandRunner,
    tool: String,
    manifest_path: String,
    packages: Vec<String>,
}

impl<'a> HouseRulesCommand<'a> {
    pub fn new(
        runner: &'a dyn CommandRunner,
        tool: &str,
        manifest_path: String,
        packages: Vec<String>,
    ) -> Self {
        Self {
            runner,
            tool: String::from(tool),
            manifest_path,
            packages,
        }
    }

    pub fn run(&self) -> Result<(), GateFailure> {
        let binary = format!("cargo-{}", self.tool);
        if !self.runner.is_available(&binary) {
            return Err(GateFailure::NotInstalled(binary));
        }

        let mut args = vec![
            self.tool.clone(),
            String::from("--manifest-path"),
            self.manifest_path.clone(),
        ];
        for package in &self.packages {
            args.push(String::from("--package"));
            args.push(package.clone());
        }

        // 2 is a rule broken; anything else non-zero is the tool failing to
        // run at all. Kept apart so a bad manifest cannot read as a clean
        // codebase.
        match self.runner.run_streaming("cargo", &args)? {
            Some(0) => Ok(()),
            Some(RULE_BROKEN) => Err(GateFailure::Found(String::from(
                "a house coding rule was broken",
            ))),
            code => Err(GateFailure::CouldNotRun(code)),
        }
    }
}
