-- PostgreSQL-backed outbox / job queue consumed via FOR UPDATE SKIP LOCKED in worker.
CREATE TABLE IF NOT EXISTS background_job (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    job_type TEXT NOT NULL,
    payload JSONB NOT NULL,
    status TEXT DEFAULT 'pending' NOT NULL CHECK (status IN ('pending', 'processing', 'completed', 'dead')),
    attempts INTEGER DEFAULT 0 NOT NULL CHECK (attempts >= 0),
    max_attempts INTEGER DEFAULT 5 NOT NULL CHECK (max_attempts > 0),
    run_at TIMESTAMPTZ DEFAULT now() NOT NULL,
    locked_at TIMESTAMPTZ,
    last_error TEXT,
    completed_at TIMESTAMPTZ,

    created_at TIMESTAMPTZ DEFAULT now() NOT NULL,
    updated_at TIMESTAMPTZ DEFAULT now() NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_background_job_pending
    ON background_job (job_type, run_at, created_at)
    WHERE status = 'pending';

CREATE INDEX IF NOT EXISTS idx_background_job_processing_locked
    ON background_job (locked_at)
    WHERE status = 'processing';

CREATE INDEX IF NOT EXISTS idx_background_job_completed_at
    ON background_job (completed_at)
    WHERE status = 'completed';
