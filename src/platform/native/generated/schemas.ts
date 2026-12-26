// Generated from types.ts by `npm run types:generate`. Do not edit.
import { z } from "zod";

export const articleViewSchema = z.union([z.literal("summary"), z.literal("reader")]);

export const referenceSchema = z.union([z.object({
        "__kind": z.literal("entry"),
        id: z.string()
    }), z.object({
        "__kind": z.literal("annotation"),
        id: z.string(),
        articleId: z.string().optional()
    }), z.object({
        "__kind": z.literal("note"),
        id: z.string()
    })]);

export const feedSchema = z.object({
    id: z.string(),
    articleView: articleViewSchema.nullable(),
    url: z.string(),
    title: z.string(),
    createdAt: z.string(),
    updatedAt: z.string().nullable(),
    summary: z.string().nullable(),
    isFavorite: z.boolean(),
    entryCount: z.number(),
    unreadCount: z.number(),
    savedCount: z.number(),
    countPending: z.boolean().optional(),
    members: z.array(referenceSchema)
});

export const missingPartSchema = z.union([z.literal("nothing"), z.literal("rows"), z.literal("vectors")]);

export const indexStatusSchema = z.union([z.object({
        "state": z.literal("off")
    }), z.object({
        "state": z.literal("preparing")
    }), z.object({
        "state": z.literal("not_built")
    }), z.object({
        "state": z.literal("ready"),
        missing: missingPartSchema
    }), z.object({
        "state": z.literal("failed")
    })]);

export const rebuildStateSchema = z.union([z.object({
        "state": z.literal("idle")
    }), z.object({
        "state": z.literal("preparing")
    }), z.object({
        "state": z.literal("rows"),
        done: z.number(),
        total: z.number()
    }), z.object({
        "state": z.literal("vectors"),
        done: z.number(),
        total: z.number()
    }), z.object({
        "state": z.literal("failed")
    })]);

export const rebuildEstimateSchema = z.object({
    records: z.number(),
    rowSeconds: z.number(),
    vectorSeconds: z.number()
});

export const tagSchema = z.object({
    id: z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID"),
    name: z.string().min(1)
});

export const tagMergeSchema = z.object({
    sourceId: z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID"),
    destinationId: z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID"),
    survivorId: z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID"),
    destinationName: z.string()
});

export const tagSnapshotSchema = z.object({
    tags: z.array(tagSchema),
    renaming: z.array(z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID")),
    deleting: z.array(z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID")),
    merging: z.array(tagMergeSchema)
});

export const entryTagChangeSchema = z.object({
    entryId: z.string(),
    tagId: z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID"),
    assigned: z.boolean()
});

export const annotationTagChangeSchema = z.object({
    entryId: z.string(),
    annotationId: z.string(),
    tagId: z.string().regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$/, "Must be a version 4 UUID"),
    assigned: z.boolean()
});
