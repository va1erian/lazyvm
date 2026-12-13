package watch;

import lazy.os.Notification;
import os.lazy.healthd.v1.HealthdTopics;

/** A Java app for tools/package_test.py: it watches every service's health and posts a
 * notification, so its package needs a subscription and the notification service. */
public class Watch {
    public static void main(String[] args) {
        HealthdTopics.systemHealthFilter(null);
        Notification.error("A service is down").post();
    }
}
