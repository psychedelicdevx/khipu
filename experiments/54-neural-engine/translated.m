#import "arrays.h"

enum { TASKS = 100000 };

static void copy(MLMultiArray *data, __fp16 *packed, int first, int tasks, bool out) {
    [data getMutableBytesWithHandler:^(void *bytes, NSInteger length, NSArray<NSNumber *> *strides) {
        long plane = strides[1].longValue, line = strides[2].longValue, width = data.shape[3].longValue;
        if (!out) memset(bytes, 0, length);
        for (int channel = 0; channel < data.shape[1].intValue; channel++)
            for (long task = 0; task < tasks; task += width) {
                __fp16 *here = (__fp16 *)bytes + channel * plane + task / width * line;
                __fp16 *there = packed + (long)channel * TASKS + first + task;
                size_t size = MIN(width, tasks - task) * sizeof(__fp16);
                memcpy(out ? there : here, out ? here : there, size);
            }
    }];
}

int main(int count, char **arguments) {
    @autoreleasepool {
        NSString *path = @(arguments[1]);
        int calls = atoi(arguments[2]), runs = atoi(arguments[3]);
        MLModelConfiguration *configuration = [MLModelConfiguration new];
        configuration.computeUnits = MLComputeUnitsCPUAndNeuralEngine;
        NSError *error;
        MLModel *model = [MLModel modelWithContentsOfURL:[NSURL fileURLWithPath:[path stringByAppendingString:@".mlmodelc"]] configuration:configuration error:&error];
        NSMutableData *packed = [NSMutableData dataWithContentsOfFile:[path stringByAppendingString:@".start"]];
        if (!model || !packed) { fprintf(stderr, "%s\n", error.description.UTF8String); return 1; }
        NSArray<NSNumber *> *shape = model.modelDescription.inputDescriptionsByName[@"before"].multiArrayConstraint.shape;
        int size = shape[2].intValue * shape[3].intValue;
        MLMultiArray *data[2] = {array(shape), array(shape)};
        NSMutableData *end = [NSMutableData dataWithLength:packed.length];
        for (int run = 0; run < runs; run++) @autoreleasepool {
            for (int first = 0; first < TASKS; first += size) {
                int tasks = MIN(size, TASKS - first), side = 0;
                copy(data[0], packed.mutableBytes, first, tasks, false);
                for (int call = 0; call < calls; call++, side = !side) {
                    MLPredictionOptions *options = [MLPredictionOptions new];
                    options.outputBackings = @{@"after": data[!side]};
                    if (![model predictionFromFeatures:wrap(@"before", data[side]) options:options error:&error]) {
                        fprintf(stderr, "%s\n", error.description.UTF8String);
                        return 1;
                    }
                }
                copy(data[side], end.mutableBytes, first, tasks, true);
            }
        }
        if (count > 4) [end writeToFile:[path stringByAppendingString:@".end"] atomically:NO];
    }
}
