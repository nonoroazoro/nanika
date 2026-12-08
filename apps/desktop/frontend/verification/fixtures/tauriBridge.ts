import { createLauncherFixtureBridge } from "./launcher/createLauncherFixtureBridge";

const defaultFixture = createLauncherFixtureBridge();
defaultFixture.installWindowHooks();

export const tauriBridge = defaultFixture.bridge;
export const {
    allowTextRead,
    failNextConfigurationSave,
    changeLauncherLanguage,
    setCatalogWarning,
    completeViewFailure,
    completeConversationRestore,
    publishConversationFeedback,
    publishConversationStatus,
    publishContinuousTranscript,
    publishActivityPhase,
    publishSubmissionReply
} = defaultFixture.controls;
