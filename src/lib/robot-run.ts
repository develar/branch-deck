// The restart and the cancel of a robot from every surface that offers them (the robot menu, its details, the robots
// indicator, a toast, the hold of a push): the intents `RestartRobot` and `CancelRobot` Rust plans and runs
// (`operations::robot`; openspec/specs/branch/patronus/spec.md, "Restart and cancel"). A restart pushes first while the branch has
// work its remote lacks, the running robot canceled before the push; a cancel of a robot that finished meanwhile is
// answered as it ended. The page only words how it went: the next state of the toast of the robot ("Safe Push
// restarted", "Safe Push is canceling"), the remote that moved with the push that restarts it, or why not.
import { openUrl } from "@tauri-apps/plugin-opener"
import type { Outcome, PatronusRobot, RobotResult, RunningOperation } from "@/lib/bindings"
import { getErrorCode, notifyError } from "@/lib/errors"
import { formatPushMode, formatRobotSubject } from "@/lib/patronus"
import { showRemoteMovedToast } from "@/lib/push-run"
import { showRobotToast } from "@/lib/robot-toast"
import { showToast } from "@/lib/toast-message"
import type { IntentRun } from "@/model/intents"
import { cancelIntent, failedEffect, runFailure, runIntent } from "@/model/intents"
import { subjectKeyOf } from "@/presenters/remote-commits"
import { getBranch } from "@/stores/branch-sync"
import { requestRemoteCommits } from "@/stores/remote-commits"
import { getSelectedRepositoryPath, isSelectedRepository } from "@/stores/repository"

/**
 * Says that a robot restarted or is canceling, in the toast of the robot: "Safe Push restarted" / "auth → master", with
 * "Open in Patronus" (a toast about an object opens it); Activity has it from the journal of the repository
 */
export function announceRobot(title: string, robot: PatronusRobot, repositoryPath: string): void {
  showRobotToast(title, robot, repositoryPath)
}

/** What a restart or a cancel answered of the robot, when it ran */
function robotResult(outcome: Outcome): RobotResult | null {
  return outcome.result.kind === "robot" ? outcome.result : null
}

/** The robot a restart started (`run` of `RestartRobot`); null when it started none */
export function restartedOf(run: IntentRun): PatronusRobot | null {
  return run.kind === "ran" ? (robotResult(run.outcome)?.robot ?? null) : null
}

/**
 * Says why a restart or a cancel of a robot did not get there under `title`: what its plan refuses and the facts that
 * changed before its effect in an info toast (nothing failed, the user decides again), what failed in an error toast
 */
function tellFailure(title: string, run: IntentRun, noPlan: string): void {
  const failure = runFailure(run, noPlan)
  const failed = run.kind === "failed" || (run.kind === "ran" && failedEffect(run.outcome) !== null)
  if (failed && failure !== null) {
    notifyError(title, failure)
  } else {
    showToast({ type: "info", title, description: typeof failure === "string" ? failure : (failure?.message ?? noPlan) })
  }
}

/**
 * Restarts `robot` in `repositoryPath` (the repository the main window shows, where its action ran): in the toast of
 * the robot "Safe Push restarted", in place of its own (a failed robot's toast becomes the restart); the push it makes
 * first shows on the push button of its branch or of its whole stack. A push the remote refused because the remote
 * branch moved meanwhile opens the toast of the moved remote, whose push restarts the robot (it is canceled then); a
 * refusal, a failure or a change of the facts is said in a toast; one by the remote commits its push would drop opens
 * the dialog that shows them, whose Replace and Restart restarts over the remote head it showed (`overRemote`). Resolves
 * to the new robot
 */
export async function restartRobot(robot: PatronusRobot, repositoryPath: string = getSelectedRepositoryPath(), overRemote?: string): Promise<PatronusRobot | null> {
  const mode = formatPushMode(robot.pushMode)
  // the push it makes first shows on the push button of its branch, or of its whole stack (the operation of the view)
  const run = await runIntent(repositoryPath, { kind: "restartRobot", robotId: robot.id, ...(overRemote !== undefined && { overRemote }) })
  const restarted = restartedOf(run)
  if (restarted !== null) {
    announceRobot(`${mode} restarted`, restarted, repositoryPath)
    return restarted
  }
  if (run.kind === "refused" && run.reason.code === "dropsRemote" && isSelectedRepository(repositoryPath)) {
    requestRemoteCommits({
      key: subjectKeyOf(run.reason.subject),
      replace: { label: "Replace and Restart", run: remoteTip => void restartRobot(robot, repositoryPath, remoteTip) },
    })
    return null
  }
  const failed = run.kind === "ran" ? failedEffect(run.outcome) : null
  const moved = robot.branchName === null ? undefined : getBranch(robot.branchName)?.remoteStatus
  if (failed?.effect.kind === "push" && getErrorCode(failed.error) === "lease_rejected" && robot.branchName !== null && moved != null) {
    await showRemoteMovedToast(repositoryPath, robot.branchName, moved, true)
    return null
  }
  tellFailure(`Cannot restart the ${mode}`, run, `Patronus offers no restart of ${formatRobotSubject(robot)} now`)
  return null
}

/**
 * Cancels `robot` in `repositoryPath`: in the toast of the robot "Safe Push is canceling"; one that finished meanwhile
 * is answered as it ended ("Safe Push already finished"), nothing canceled. Resolves to the robot as the cancel left it
 */
export async function cancelRobot(robot: PatronusRobot, repositoryPath: string = getSelectedRepositoryPath()): Promise<PatronusRobot | null> {
  const mode = formatPushMode(robot.pushMode)
  const run = await runIntent(repositoryPath, { kind: "cancelRobot", robotId: robot.id })
  const result = run.kind === "ran" && failedEffect(run.outcome) === null ? robotResult(run.outcome) : null
  if (result?.robot == null) {
    tellFailure(`Cannot cancel the ${mode}`, run, `Patronus lists no running ${mode} of ${formatRobotSubject(robot)}`)
    return null
  }
  announceRobot(result.alreadyFinished ? `${mode} already finished` : `${mode} is canceling`, result.robot, repositoryPath)
  return result.robot
}

/** The subject of the start `operation` as its row names it: the branch, the root of a whole stack */
function startSubject(operation: RunningOperation): string {
  const intent = operation.intent
  if (intent.kind !== "land") {
    return "the start"
  }
  return intent.subject.kind === "branch" ? intent.subject.name : intent.subject.root
}

/** Opens where the robot of a start whose answer was lost would be: Patronus, or the pull request of its comment */
export function openUnknownStart(operation: RunningOperation): void {
  const url = operation.step.kind === "startUnknown" ? operation.step.url : null
  if (url !== null) {
    openUrl(url).catch((error: unknown) => notifyError("Cannot open the start", error))
  }
}

/**
 * Cancel of a start of this process before its robot starts (`cancel_operation`): no effect starts after the one that
 * runs, a push that sends goes to its end; the outcome of the start says what was done
 */
export async function cancelStart(operation: RunningOperation): Promise<void> {
  await cancelIntent(operation.id)
}

/**
 * Forget This Start of a start whose answer was lost (`ForgetStart`, `operations::forget`) in `repositoryPath`: its
 * record leaves the operations registry, so the subject can start again; the toast says Patronus may still run it and
 * opens where its robot would be. A refusal or a failure is said in a toast
 */
export async function forgetStart(operation: RunningOperation, repositoryPath: string = getSelectedRepositoryPath()): Promise<void> {
  const subject = startSubject(operation)
  const run = await runIntent(repositoryPath, { kind: "forgetStart", op: operation.id })
  if (run.kind === "ran" && failedEffect(run.outcome) === null) {
    const url = operation.step.kind === "startUnknown" ? operation.step.url : null
    showToast({
      type: "info",
      title: `Forgot the start of ${subject}`,
      description: "Patronus may still run it: its robot shows once Patronus lists it",
      ...(url !== null && {
        action: {
          children: operation.step.kind === "startUnknown" && operation.step.pullRequest !== null ? "Open Pull Request" : "Open in Patronus",
          onClick: () => openUnknownStart(operation),
        },
      }),
    })
    return
  }
  tellFailure(`Cannot forget the start of ${subject}`, run, "The start is no longer recorded")
}
