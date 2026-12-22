// The live session as the frontend sees it: a localectl on PATH with this
// `status`, and the time zone. A test that reads the region must not depend
// on the settings of the machine it runs on (#651).
//
// SPDX-License-Identifier: GPL-3.0-only

#pragma once

#include <QByteArray>
#include <QFile>
#include <QTemporaryDir>

class LiveSession
{
public:
    LiveSession(const QByteArray &status, const QByteArray &zone)
        : m_path(qgetenv("PATH")), m_hadZone(qEnvironmentVariableIsSet("TZ")), m_zone(qgetenv("TZ"))
    {
        QFile tool(m_dir.filePath(QStringLiteral("localectl")));
        const QByteArray script = "#!/bin/sh\ncat <<'EOF'\n" + status + "EOF\n";
        m_ok = m_dir.isValid() && tool.open(QIODevice::WriteOnly) && tool.write(script) == script.size();
        tool.close();
        m_ok = m_ok && tool.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        qputenv("PATH", m_dir.path().toLocal8Bit() + ':' + m_path);
        qputenv("TZ", zone);
    }
    ~LiveSession()
    {
        qputenv("PATH", m_path);
        if (m_hadZone)
            qputenv("TZ", m_zone);
        else
            qunsetenv("TZ");
    }
    LiveSession(const LiveSession &) = delete;
    LiveSession &operator=(const LiveSession &) = delete;

    bool ok() const { return m_ok; }

private:
    QTemporaryDir m_dir;
    QByteArray m_path;
    bool m_hadZone;
    QByteArray m_zone;
    bool m_ok = false;
};
