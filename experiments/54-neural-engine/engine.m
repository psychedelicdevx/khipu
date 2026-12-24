#import <CoreML/CoreML.h>
#import <CoreVideo/CoreVideo.h>
#import <sys/resource.h>

enum { TASKS = 100000, TURNS = 1000, MODULUS = 1000003, UNIT = 2048, BASE = 1024 };

static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e6; }

static double processor(void) {
    struct rusage usage;
    getrusage(RUSAGE_SELF, &usage);
    return (usage.ru_utime.tv_sec + usage.ru_stime.tv_sec) * 1e3 + (usage.ru_utime.tv_usec + usage.ru_stime.tv_usec) / 1e3;
}

static MLMultiArray *array(NSArray<NSNumber *> *shape) {
    size_t width = shape[3].intValue, height = shape[1].intValue * shape[2].intValue;
    CVPixelBufferRef buffer;
    NSDictionary *options = @{(id)kCVPixelBufferIOSurfacePropertiesKey: @{}};
    CVPixelBufferCreate(NULL, width, height, kCVPixelFormatType_OneComponent16Half, (__bridge CFDictionaryRef)options, &buffer);
    return [[MLMultiArray alloc] initWithPixelBuffer:buffer shape:shape];
}

static id<MLFeatureProvider> wrap(NSString *name, MLMultiArray *data) {
    return [[MLDictionaryFeatureProvider alloc] initWithDictionary:@{name: data} error:nil];
}

static void devices(NSURL *url, MLModelConfiguration *configuration) {
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    [MLComputePlan loadContentsOfURL:url configuration:configuration completionHandler:^(MLComputePlan *plan, NSError *error) {
        NSCountedSet *kinds = [NSCountedSet new];
        for (MLModelStructureProgramOperation *one in plan.modelStructure.program.functions[@"main"].block.operations) {
            MLComputePlanDeviceUsage *usage = [plan computeDeviceUsageForMLProgramOperation:one];
            if (usage) [kinds addObject:[NSString stringWithFormat:@"%@ %@", one.operatorName, NSStringFromClass([(id)usage.preferredComputeDevice class])]];
        }
        for (NSString *kind in kinds) printf("plan: %lu × %s\n", [kinds countForObject:kind], kind.UTF8String);
        dispatch_semaphore_signal(done);
    }];
    dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
}

int main(int count, char **arguments) {
    @autoreleasepool {
        double begun = now();
        NSURL *url = [NSURL fileURLWithPath:@(arguments[1])];
        NSString *where = @(arguments[2]);
        int turns = atoi(arguments[3]), runs = atoi(arguments[4]);
        bool verbose = count > 5;
        MLModelConfiguration *configuration = [MLModelConfiguration new];
        configuration.computeUnits = [where isEqual:@"cpu"] ? MLComputeUnitsCPUOnly
            : [where isEqual:@"gpu"] ? MLComputeUnitsCPUAndGPU : MLComputeUnitsCPUAndNeuralEngine;
        NSError *error;
        MLModel *model = [MLModel modelWithContentsOfURL:url configuration:configuration error:&error];
        if (!model) { fprintf(stderr, "%s\n", error.description.UTF8String); return 1; }
        double loaded = now();
        if (verbose) devices(url, configuration);

        NSArray<NSNumber *> *shape = model.modelDescription.inputDescriptionsByName[@"before"].multiArrayConstraint.shape;
        int size = shape[2].intValue * shape[3].intValue;
        MLMultiArray *data[2] = {array(shape), array(shape)};
        MLPredictionOptions *options[2];
        id<MLFeatureProvider> inputs[2];
        for (int side = 0; side < 2; side++) {
            options[side] = [MLPredictionOptions new];
            options[side].outputBackings = @{@"after": data[!side]};
            inputs[side] = wrap(@"before", data[side]);
        }
        int *answers = malloc(TASKS * sizeof(int));
        for (int run = 0; run < runs; run++) @autoreleasepool {
            double start = now(), used = processor();
            for (int first = 0; first < TASKS; first += size) {
                int tasks = MIN(size, TASKS - first), width = shape[3].intValue;
                [data[0] getMutableBytesWithHandler:^(void *bytes, NSInteger length, NSArray<NSNumber *> *strides) {
                    long plane = strides[1].longValue, line = strides[2].longValue;
                    memset(bytes, 0, length);
                    for (int task = 0; task < size; task++) {
                        __fp16 *state = (__fp16 *)bytes + task / width * line + task % width;
                        int seed = task < tasks ? first + task + 1 : 0;
                        state[4 * plane] = (float)(seed % BASE) / UNIT;
                        state[5 * plane] = (float)(seed / BASE) / UNIT;
                    }
                }];
                int side = 0;
                for (int turn = 0; turn < TURNS; turn += turns, side = !side)
                    if (![model predictionFromFeatures:inputs[side] options:options[side] error:&error]) {
                        fprintf(stderr, "%s\n", error.description.UTF8String);
                        return 1;
                    }
                MLMultiArray *last = data[side];
                [last getBytesWithHandler:^(const void *bytes, NSInteger length) {
                    long plane = last.strides[1].longValue, line = last.strides[2].longValue;
                    for (int task = 0; task < tasks; task++) {
                        const __fp16 *state = (const __fp16 *)bytes + task / width * line + task % width;
                        answers[first + task] = (state[0] + BASE * (float)state[plane]) * UNIT;
                    }
                }];
            }
            if (verbose) printf("run %d: %.2f ms, processor %.2f ms\n", run, now() - start, processor() - used);
        }
        long sum = 0;
        for (int task = 0; task < TASKS; task++) sum += answers[task];
        printf("%ld\n", sum);
        if (verbose) {
            int wrong = 0;
            for (long task = 0; task < TASKS; task++) {
                long total = 0;
                for (long i = 0; i < TURNS; i++) total = (total + i * (task + 1)) % MODULUS;
                wrong += total != answers[task];
            }
            printf("%d of %d wrong, loaded in %.1f ms, all %.1f ms\n", wrong, TASKS, loaded - begun, now() - begun);
        }
    }
}
