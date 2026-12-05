use std::sync::Arc;

use log::{info, warn};
use miio_v1::{FanSpeed, RobotController, RobotState, RobotStatus};
use rs_matter::dm::clusters::decl::globals::{
    ErrorStateStructBuilder, OperationalStateStructArrayBuilder, OperationalStateStructBuilder,
};
use rs_matter::dm::clusters::decl::rvc_operational_state::{
    self, ClusterHandler, CommandId, ErrorStateEnum, OperationalCommandResponseBuilder,
    OperationalStateEnum, FULL_CLUSTER,
};
use rs_matter::dm::clusters::mode::rvc_clean_mode::ModeTag as CleanTag;
use rs_matter::dm::clusters::mode::rvc_run_mode::ModeTag as RunTag;
use rs_matter::dm::clusters::mode::{
    rvc_clean_mode, rvc_run_mode, Mode, ModeChangeError, ModeHooks, ModeId, ModeTag,
};
use rs_matter::dm::{ArrayAttributeRead, Cluster, Dataver, InvokeContext, ReadContext};
use rs_matter::error::{Error, ErrorCode};
use rs_matter::tlv::{
    Nullable, NullableBuilder, TLVBuilderParent, Utf8StrArrayBuilder, Utf8StrBuilder,
};
use rs_matter::with;

pub const RVC_ENDPOINT_ID: u16 = 1;

pub const RUN_MODE_IDLE: ModeId = 1;
pub const RUN_MODE_CLEANING: ModeId = 2;

pub const CLEAN_MODE_MIN: ModeId = 5;
pub const CLEAN_MODE_LOW: ModeId = 6;
pub const CLEAN_MODE_MEDIUM: ModeId = 7;
pub const CLEAN_MODE_HIGH: ModeId = 8;
pub const CLEAN_MODE_MAX: ModeId = 9;

const RUN_MODES: &[Mode<RunTag>] = &[
    Mode::new(RUN_MODE_IDLE, "Idle", &[ModeTag::Standard(RunTag::Idle)]),
    Mode::new(
        RUN_MODE_CLEANING,
        "Cleaning",
        &[ModeTag::Standard(RunTag::Cleaning)],
    ),
];

const CLEAN_MODES: &[Mode<CleanTag>] = &[
    Mode::new(
        CLEAN_MODE_MIN,
        "Vacuum (Min)",
        &[ModeTag::Standard(CleanTag::Vacuum), ModeTag::Standard(CleanTag::Min)],
    ),
    Mode::new(
        CLEAN_MODE_LOW,
        "Vacuum (Quiet)",
        &[ModeTag::Standard(CleanTag::Vacuum), ModeTag::Standard(CleanTag::Quiet)],
    ),
    Mode::new(
        CLEAN_MODE_MEDIUM,
        "Vacuum (Auto)",
        &[ModeTag::Standard(CleanTag::Vacuum), ModeTag::Standard(CleanTag::Auto)],
    ),
    Mode::new(
        CLEAN_MODE_HIGH,
        "Vacuum (Quick)",
        &[ModeTag::Standard(CleanTag::Vacuum), ModeTag::Standard(CleanTag::Quick)],
    ),
    Mode::new(
        CLEAN_MODE_MAX,
        "Vacuum (Max)",
        &[ModeTag::Standard(CleanTag::Vacuum), ModeTag::Standard(CleanTag::Max)],
    ),
];

pub fn map_status_to_run_mode(status: &RobotStatus) -> ModeId {
    match status.state {
        RobotState::Cleaning
        | RobotState::SpotCleaning
        | RobotState::ZoneCleaning
        | RobotState::SegmentCleaning => RUN_MODE_CLEANING,
        _ => RUN_MODE_IDLE,
    }
}

pub fn map_fan_to_clean_mode(speed: FanSpeed) -> ModeId {
    match speed {
        FanSpeed::Min => CLEAN_MODE_MIN,
        FanSpeed::Low => CLEAN_MODE_LOW,
        FanSpeed::Medium => CLEAN_MODE_MEDIUM,
        FanSpeed::High => CLEAN_MODE_HIGH,
        FanSpeed::Max => CLEAN_MODE_MAX,
    }
}

pub fn map_clean_mode_to_fan(mode: ModeId) -> Option<FanSpeed> {
    match mode {
        CLEAN_MODE_MIN => Some(FanSpeed::Min),
        CLEAN_MODE_LOW => Some(FanSpeed::Low),
        CLEAN_MODE_MEDIUM => Some(FanSpeed::Medium),
        CLEAN_MODE_HIGH => Some(FanSpeed::High),
        CLEAN_MODE_MAX => Some(FanSpeed::Max),
        _ => None,
    }
}

pub fn map_status_to_op_state(status: &RobotStatus) -> OperationalStateEnum {
    match status.state {
        RobotState::Docked | RobotState::Idle => {
            if status.battery < 100 && status.state == RobotState::Docked {
                OperationalStateEnum::Charging
            } else {
                OperationalStateEnum::Docked
            }
        }
        RobotState::Cleaning
        | RobotState::SpotCleaning
        | RobotState::ZoneCleaning
        | RobotState::SegmentCleaning
        | RobotState::ManualControl
        | RobotState::Moving => OperationalStateEnum::Running,
        RobotState::Paused => OperationalStateEnum::Paused,
        RobotState::Returning => OperationalStateEnum::SeekingCharger,
        RobotState::Error => OperationalStateEnum::VError,
        RobotState::Unknown => OperationalStateEnum::Stopped,
    }
}

/// `RvcRunMode` (`0x0054`) hooks forwarding Idle / Cleaning transitions to `RobotController`.
pub struct RvcRunModeLogic {
    robot: Arc<dyn RobotController>,
}

impl RvcRunModeLogic {
    pub fn new(robot: Arc<dyn RobotController>) -> Self {
        Self { robot }
    }
}

impl ModeHooks for RvcRunModeLogic {
    const CLUSTER: Cluster<'static> = rvc_run_mode::CLUSTER;
    type ModeTag = RunTag;
    const CURRENT_MODE: ModeId = RUN_MODE_IDLE;

    fn supported_modes(&self) -> &[Mode<'_, RunTag>] {
        RUN_MODES
    }

    fn change_to_mode(&self, mode: ModeId) -> Result<(), ModeChangeError> {
        info!("[matter] RvcRunMode -> {}", mode);
        let res = match mode {
            RUN_MODE_CLEANING => self.robot.start(),
            RUN_MODE_IDLE => self.robot.stop(),
            _ => return Err(ModeChangeError::generic("unsupported run mode")),
        };
        if let Err(e) = res {
            warn!("[matter] RvcRunMode command failed: {}", e);
            return Err(ModeChangeError::generic("robot command failed"));
        }
        Ok(())
    }
}

/// `RvcCleanMode` (`0x0055`) hooks forwarding fan preset transitions to `RobotController`.
pub struct RvcCleanModeLogic {
    robot: Arc<dyn RobotController>,
}

impl RvcCleanModeLogic {
    pub fn new(robot: Arc<dyn RobotController>) -> Self {
        Self { robot }
    }
}

impl ModeHooks for RvcCleanModeLogic {
    const CLUSTER: Cluster<'static> = rvc_clean_mode::CLUSTER;
    type ModeTag = CleanTag;
    const CURRENT_MODE: ModeId = CLEAN_MODE_MEDIUM;

    fn supported_modes(&self) -> &[Mode<'_, CleanTag>] {
        CLEAN_MODES
    }

    fn change_to_mode(&self, mode: ModeId) -> Result<(), ModeChangeError> {
        let Some(fan) = map_clean_mode_to_fan(mode) else {
            return Err(ModeChangeError::generic("unsupported clean mode"));
        };
        info!("[matter] RvcCleanMode -> {} ({:?})", mode, fan);
        if let Err(e) = self.robot.set_fan_speed(fan) {
            warn!("[matter] RvcCleanMode command failed: {}", e);
            return Err(ModeChangeError::generic("fan speed command failed"));
        }
        Ok(())
    }
}

pub const RVC_OP_STATE_CLUSTER: Cluster<'static> = FULL_CLUSTER
    .with_attrs(with!(required))
    .with_cmds(with!(CommandId::Pause | CommandId::Resume | CommandId::GoHome));

const SUPPORTED_STATES: &[OperationalStateEnum] = &[
    OperationalStateEnum::Stopped,
    OperationalStateEnum::Running,
    OperationalStateEnum::Paused,
    OperationalStateEnum::VError,
    OperationalStateEnum::SeekingCharger,
    OperationalStateEnum::Charging,
    OperationalStateEnum::Docked,
];

/// `RvcOperationalState` (`0x0061`) cluster handler backed by `RobotController`.
pub struct RvcOpStateHandler {
    dataver: Dataver,
    robot: Arc<dyn RobotController>,
}

impl RvcOpStateHandler {
    pub fn new(dataver: Dataver, robot: Arc<dyn RobotController>) -> Self {
        Self { dataver, robot }
    }

    fn current_status(&self) -> Option<RobotStatus> {
        self.robot.status().ok()
    }
}

impl ClusterHandler for RvcOpStateHandler {
    const CLUSTER: Cluster<'static> = RVC_OP_STATE_CLUSTER;

    fn dataver(&self) -> u32 {
        self.dataver.get()
    }

    fn dataver_changed(&self) {
        self.dataver.changed();
    }

    fn phase_list<P: TLVBuilderParent>(
        &self,
        _ctx: impl ReadContext,
        builder: ArrayAttributeRead<NullableBuilder<P, Utf8StrArrayBuilder<P>>, Utf8StrBuilder<P>>,
    ) -> Result<P, Error> {
        match builder {
            ArrayAttributeRead::ReadAll(b) | ArrayAttributeRead::ReadNone(b) => Ok(b.null()?),
            ArrayAttributeRead::ReadOne(_, _) => Err(ErrorCode::ConstraintError.into()),
        }
    }

    fn current_phase(&self, _ctx: impl ReadContext) -> Result<Nullable<u8>, Error> {
        Ok(Nullable::none())
    }

    fn operational_state_list<P: TLVBuilderParent>(
        &self,
        _ctx: impl ReadContext,
        builder: ArrayAttributeRead<
            OperationalStateStructArrayBuilder<P>,
            OperationalStateStructBuilder<P>,
        >,
    ) -> Result<P, Error> {
        match builder {
            ArrayAttributeRead::ReadAll(mut array) => {
                for state in SUPPORTED_STATES {
                    array = array
                        .push()?
                        .operational_state_id(*state as u8)?
                        .operational_state_label(None)?
                        .end()?;
                }
                array.end()
            }
            ArrayAttributeRead::ReadOne(idx, item) => {
                let state = SUPPORTED_STATES
                    .get(idx as usize)
                    .ok_or(ErrorCode::ConstraintError)?;
                item.operational_state_id(*state as u8)?
                    .operational_state_label(None)?
                    .end()
            }
            ArrayAttributeRead::ReadNone(array) => array.end(),
        }
    }

    fn operational_state(&self, _ctx: impl ReadContext) -> Result<u8, Error> {
        let state = self
            .current_status()
            .map(|s| map_status_to_op_state(&s))
            .unwrap_or(OperationalStateEnum::Stopped);
        Ok(state as u8)
    }

    fn operational_error<P: TLVBuilderParent>(
        &self,
        _ctx: impl ReadContext,
        builder: ErrorStateStructBuilder<P>,
    ) -> Result<P, Error> {
        let err = match self.current_status() {
            Some(s) if s.error_code != 0 => ErrorStateEnum::UnableToCompleteOperation,
            _ => ErrorStateEnum::NoError,
        };
        builder
            .error_state_id(err as u8)?
            .error_state_label(None)?
            .error_state_details(None)?
            .end()
    }

    fn handle_pause<P: TLVBuilderParent>(
        &self,
        _ctx: impl InvokeContext,
        response: OperationalCommandResponseBuilder<P>,
    ) -> Result<P, Error> {
        info!("[matter] RvcOperationalState::Pause");
        let err = match self.robot.pause() {
            Ok(()) => {
                self.dataver_changed();
                ErrorStateEnum::NoError
            }
            Err(e) => {
                warn!("[matter] Pause failed: {}", e);
                ErrorStateEnum::UnableToCompleteOperation
            }
        };
        response
            .command_response_state()?
            .error_state_id(err as u8)?
            .error_state_label(None)?
            .error_state_details(None)?
            .end()?
            .end()
    }

    fn handle_resume<P: TLVBuilderParent>(
        &self,
        _ctx: impl InvokeContext,
        response: OperationalCommandResponseBuilder<P>,
    ) -> Result<P, Error> {
        info!("[matter] RvcOperationalState::Resume");
        let err = match self.robot.start() {
            Ok(()) => {
                self.dataver_changed();
                ErrorStateEnum::NoError
            }
            Err(e) => {
                warn!("[matter] Resume failed: {}", e);
                ErrorStateEnum::UnableToStartOrResume
            }
        };
        response
            .command_response_state()?
            .error_state_id(err as u8)?
            .error_state_label(None)?
            .error_state_details(None)?
            .end()?
            .end()
    }

    fn handle_go_home<P: TLVBuilderParent>(
        &self,
        _ctx: impl InvokeContext,
        response: OperationalCommandResponseBuilder<P>,
    ) -> Result<P, Error> {
        info!("[matter] RvcOperationalState::GoHome");
        let err = match self.robot.home() {
            Ok(()) => {
                self.dataver_changed();
                ErrorStateEnum::NoError
            }
            Err(e) => {
                warn!("[matter] GoHome failed: {}", e);
                ErrorStateEnum::UnableToCompleteOperation
            }
        };
        response
            .command_response_state()?
            .error_state_id(err as u8)?
            .error_state_label(None)?
            .error_state_details(None)?
            .end()?
            .end()
    }
}

pub fn rvc_op_state_adapt(handler: &RvcOpStateHandler) -> rvc_operational_state::HandlerAdaptor<&RvcOpStateHandler> {
    rvc_operational_state::HandlerAdaptor(handler)
}
