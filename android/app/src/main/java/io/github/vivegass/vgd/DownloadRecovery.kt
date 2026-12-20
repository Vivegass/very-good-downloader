package io.github.vivegass.vgd

import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.OutOfQuotaPolicy
import androidx.work.WorkManager
import androidx.work.WorkerParameters

/**
 * Восстановление загрузок после того, как система сняла [DownloadService] с переднего плана
 * (Android 15: лимит dataSync/specialUse, `onTimeout`).
 *
 * Работник:
 * - поднимает ядро ([Vgd.core] — при смерти процесса очередь восстанавливается из сохранения);
 * - продолжает только задачи, прерванные системой;
 * - заново запускает службу переднего плана, если по очереди ещё есть работа.
 *
 * Задача уникальная (`KEEP`), с сетевым constraint и expedited (при нехватке квоты — обычный
 * запуск). Возвращается только `success`/`failure`: без retry — запрос нельзя превратить в busy loop.
 */
class DownloadRecovery(ctx: Context, params: WorkerParameters) : CoroutineWorker(ctx, params) {
    override suspend fun getForegroundInfo(): ForegroundInfo {
        val n = Notifications.progress(applicationContext, Vgd.jobs.value)
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ForegroundInfo(NOTIFICATION_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            ForegroundInfo(NOTIFICATION_ID, n)
        }
    }

    override suspend fun doWork(): Result {
        return try {
            // Expedited-запрос на Android 12+ сам держит FGS; явный setForeground нужен для «обычного»
            // fallback (квота кончилась). Если система не даёт FGS — не страшно: продолжаем без него.
            try {
                setForeground(getForegroundInfo())
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (_: IllegalStateException) {
                // Foreground service start restricted by the OS.
            }
            val core = Vgd.core()
            core.resumeSystem()
            val active = core.active()
            Vgd.addLog(if (active) T("Восстановление загрузок: очередь продолжена.", "Download recovery: Queue resumed.") else T("Восстановление загрузок: очередь пуста.", "Download recovery: Queue is empty."))
            if (active) DownloadService.start(applicationContext)
            Result.success()
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Throwable) {
            Vgd.addLog(T("Ошибка: восстановление загрузок: ${e.text()}", "Error: Download recovery: ${e.text()}"))
            Result.failure()
        }
    }

    companion object {
        const val UNIQUE_NAME = "download-recovery"
        private const val NOTIFICATION_ID = Notifications.PROGRESS_ID

        /** Запрос восстановления: сеть + expedited с безопасным fallback. */
        fun request() = OneTimeWorkRequestBuilder<DownloadRecovery>()
            .setConstraints(
                Constraints.Builder()
                    .setRequiredNetworkType(NetworkType.CONNECTED)
                    .build(),
            )
            .setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
            .build()

        /** Поставить восстановление (уникально, без дубликатов: существующий запрос сохраняется). */
        fun schedule(ctx: Context) {
            WorkManager.getInstance(ctx)
                .enqueueUniqueWork(UNIQUE_NAME, ExistingWorkPolicy.KEEP, request())
        }
    }
}
