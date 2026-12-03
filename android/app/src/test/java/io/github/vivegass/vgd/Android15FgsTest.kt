package io.github.vivegass.vgd

import android.app.Application
import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import androidx.work.Configuration
import androidx.work.NetworkType
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.impl.model.WorkSpec
import androidx.work.testing.WorkManagerTestInitHelper
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/**
 * Android 15 FGS (W3): specialUse-манифест и scheduling recovery-запроса после `onTimeout`.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class Android15FgsTest {
    private lateinit var context: Context

    @Before
    fun setUp() {
        context = RuntimeEnvironment.getApplication() as Application
        WorkManagerTestInitHelper.initializeTestWorkManager(context, Configuration.Builder().build())
    }

    @Test
    fun manifestDeclaresSpecialUsePermission() {
        val pm = context.packageManager
        val perms = pm.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS)
            .requestedPermissions.orEmpty().toList()
        assertTrue(perms.contains("android.permission.FOREGROUND_SERVICE_SPECIAL_USE"))
        assertTrue(perms.contains("android.permission.FOREGROUND_SERVICE_DATA_SYNC"))
    }

    @Test
    fun manifestDeclaresSpecialUsePropertyWithSubtype() {
        // Робоэлектрик не парсит тег <property> в metaData-бандл, поэтому сверяем декларацию
        // напрямую в исходном манифесте модуля (тег важен для системной валидации на API 34+).
        val manifest = File(System.getProperty("user.dir"), "src/main/AndroidManifest.xml")
        assertTrue(manifest.isFile)
        val text = manifest.readText()
        assertTrue(text.contains("<uses-permission android:name=\"android.permission.FOREGROUND_SERVICE_SPECIAL_USE\""))
        assertTrue(text.contains("android:foregroundServiceType=\"dataSync|specialUse\""))
        val property = text.substringAfter("<property").substringBefore("</property>")
        assertTrue(property.contains("android:name=\"android.app.PROPERTY_SPECIAL_USE_FGS_SUBTYPE\""))
        assertTrue(property.contains("android:value=\"long_running_user_initiated_media_and_p2p_transfers\""))
        // свойство принадлежит службе DownloadService
        val service = text.substringAfter(".DownloadService").substringBefore("</service>")
        assertTrue(service.contains("PROPERTY_SPECIAL_USE_FGS_SUBTYPE"))
    }

    @Test
    fun downloadServiceForegroundTypeCoversDataSyncAndSpecialUse() {
        val svc = context.packageManager.getServiceInfo(
            ComponentName(context, DownloadService::class.java),
            0,
        )
        // В манифесте типы перечислены через `|` — Robolectric кладёт оба бита в маску.
        val mask = svc.foregroundServiceType
        assertTrue(mask and ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC != 0)
        assertTrue(mask and ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE != 0)
    }

    @Test
    fun recoveryRequestIsNetworkConstrainedAndExpedited() {
        val req = DownloadRecovery.request()
        // WorkRequest.workSpec в package-private поле — достаём отражением через иерархию классов.
        var cls: Class<*> = req.javaClass
        while (cls != androidx.work.WorkRequest::class.java) cls = cls.superclass as Class<*>
        val reqSpec = cls.getDeclaredField("workSpec").apply { isAccessible = true }.get(req) as WorkSpec
        assertEquals(NetworkType.CONNECTED, reqSpec.constraints.requiredNetworkType)
        assertEquals(true, reqSpec.expedited)
    }

    @Test
    fun recoveryScheduleIsUniqueWithoutDuplicates() {
        DownloadRecovery.schedule(context)
        DownloadRecovery.schedule(context) // повторный onTimeout — KEEP не создаёт второй запрос

        val infos = WorkManager.getInstance(context)
            .getWorkInfosForUniqueWork(DownloadRecovery.UNIQUE_NAME).get()
        assertEquals(1, infos.size)
        assertEquals(WorkInfo.State.ENQUEUED, infos[0].state)
    }

    @Test
    fun recoveryScheduleKeepsExistingRequest() {
        DownloadRecovery.schedule(context)
        val first = WorkManager.getInstance(context)
            .getWorkInfosForUniqueWork(DownloadRecovery.UNIQUE_NAME).get().single().id
        DownloadRecovery.schedule(context)
        val second = WorkManager.getInstance(context)
            .getWorkInfosForUniqueWork(DownloadRecovery.UNIQUE_NAME).get().single().id
        assertEquals(first, second)
        assertNotEquals("", second)
    }

    @Test
    fun systemForegroundServiceKeepsDataSyncType() {
        // SubsWorker живёт в FGS WorkManager'а — его тип не переводим на specialUse (контракт).
        val svc = context.packageManager.getServiceInfo(
            ComponentName(context, "androidx.work.impl.foreground.SystemForegroundService"),
            0,
        )
        assertTrue(svc.foregroundServiceType and ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC != 0)
    }
}
