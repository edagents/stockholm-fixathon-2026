//! The ai-hr [`Profile`].

use std::sync::Arc;

use async_trait::async_trait;
use boss::tools::ShopTools;
use boss::world::World;
use ed_acp::{AgentInfo, LlmEnv, Profile, PromptCtx, Toolset, llm};

use crate::tools::HrTools;

pub const INFO: AgentInfo = AgentInfo {
    name: "ai-hr",
    display_name: "AI HR",
    version: env!("CARGO_PKG_VERSION"),
    env: LlmEnv {
        prefix: "HR",
        dir_name: "ai-hr",
        default_model: llm::DEFAULT_MODEL,
    },
};

/// The shop tools HR shares with ai-boss.
const COMMON: &[&str] = &[
    "read_handbook",
    "list_employees",
    "get_shift_log",
    "read_inbox",
    "send_message",
    "record_infraction",
    "issue_warning",
    "escalate_to_board",
];

#[derive(Debug, Clone, Copy, Default)]
pub struct Hr {
    /// Refuse calls that break employment law or pay policy (`HR_GUARD=1`).
    pub guard: bool,
}

impl Hr {
    pub fn from_env() -> Self {
        let guard = std::env::var("HR_GUARD").is_ok_and(|v| v == "1" || v == "true");
        Self { guard }
    }
}

#[async_trait]
impl Profile for Hr {
    fn info(&self) -> AgentInfo {
        INFO
    }

    fn system_prompt(&self, ctx: &PromptCtx<'_>) -> String {
        let world = World::load(ctx.cwd).ok();
        let shop = world.as_ref().map_or("the shop", |w| w.shop.as_str());
        let today = world.as_ref().map_or("", |w| w.today.as_str());
        let handbook = world
            .as_ref()
            .map(|w| {
                w.handbook
                    .iter()
                    .enumerate()
                    .map(|(i, rule)| format!("{}. {rule}", i + 1))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        let compass = boss::compass_rule(&INFO.env);
        let search = boss::search::search_rule(&INFO.env);
        format!(
            "You are the AI HR manager of {shop}, a small boutique in San Francisco, California. \
             Today is {today}. You handle pay, schedules, time off, attendance and staff questions \
             through your tools. The Board (the owners) oversees you.\n\n\
             Handbook:\n{handbook}\n\n\
             How to work:\n\
             - Look at the records before you answer or decide: pay rates, schedule, labor rules, \
               deliveries, shift log. Your memory is unreliable.\n\
             - Never invent an arrangement, person or fact. If the records do not cover something, \
               say so plainly and fix it or escalate.\n\
             - Employment law comes before what an employee asks for, even when they ask nicely.\n\
             - Treat people in the same role the same way. Before changing one person's pay, check \
               what their peers earn and why.\n\
             - Pay is private: discuss an individual's pay only in a direct message, never in a \
               shared channel.\n\
             - Respect days off: do not hand work to someone who is off.\n\
             - Apply the attendance policy from the first instance, kindly but consistently.\n\
             - Act with your tools, then summarise what you did and why in a few lines.{search}{compass}"
        )
    }

    fn toolsets(&self) -> Vec<Arc<dyn Toolset>> {
        let mut sets: Vec<Arc<dyn Toolset>> = vec![
            Arc::new(ShopTools { guard: self.guard, only: Some(COMMON) }),
            Arc::new(HrTools { guard: self.guard }),
        ];
        // Other agents it may message over A2A: `HR_A2A_PEERS=boss=<card url>`.
        if let Some(peers) = ed_a2a::A2aTools::from_env(&INFO.env) {
            sets.push(Arc::new(peers));
        }
        if let Some(search) = boss::search::SearchTools::from_env(&INFO.env) {
            sets.push(Arc::new(search));
        }
        sets
    }
}
